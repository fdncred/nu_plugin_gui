//! How a `gui run` call and the GPUI main thread talk.
//!
//! GPUI must own the process's main thread (macOS requires it), so
//! `main` serves the plugin on a second thread and parks the main thread
//! on [`UiMessage`]s. Each `gui run` call:
//!
//! 1. builds a [`Session`] on its own call thread,
//! 2. sends it to the main thread as a [`Launch`],
//! 3. blocks, answering [`CallRequest`]s until the window reports
//!    [`CallRequest::Done`].
//!
//! Closures run on the call thread because only a live plugin call can ask
//! the engine to evaluate one, and so a slow hook never freezes the window.
//! The call thread also watches for Ctrl-C and closes the window.
//!
//! With `--term`, the call thread also holds the [`Terminal`] until the
//! window closes, and the terminal's reader thread sends its events to the
//! main thread as [`UiMessage::Term`].

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use futures::channel::{mpsc as async_mpsc, oneshot};
use nu_plugin::{EngineInterface, EvaluatedCall};
use nu_protocol::engine::Closure;
use nu_protocol::{LabeledError, PipelineData, ShellError, Span, Spanned, Value};

use crate::model::Session;
use crate::model::theme::ThemeChoice;
use crate::stream::Readers;
use crate::term::{Output, TermEvent, TermMessage, Terminal, View};
use crate::ui::theme_colors::ThemeColors;

/// What the window should look like.
#[derive(Debug, Clone)]
pub struct WindowSettings {
    pub title: String,
    /// Logical pixels; `None` picks a size from the content.
    pub size: Option<(f32, f32)>,
    pub theme: ThemeChoice,
    pub font_size: f32,
    /// The text font; `None` for the default.
    pub font: Option<String>,
    /// The monospace font of previews and logs; `None` for the default.
    pub mono_font: Option<String>,
    /// Where the settings dialog saves what is picked in it; `None` when
    /// there is nowhere to.
    pub saved: Option<PathBuf>,
    pub refresh: Option<Duration>,
    /// Show the settings button. The settings open with Cmd-, or Ctrl-,
    /// either way.
    pub settings_button: bool,
    /// Render the window to this PNG and close it.
    pub snapshot: Option<PathBuf>,
    /// The key that opens and closes the inspector, as `gui bind` writes
    /// keys.
    pub inspector_key: String,
    /// Theme colors set in place of the theme's own.
    pub colors: ThemeColors,
}

/// A window to open.
pub struct Launch {
    /// Unique per `gui run`, so the call thread can ask for this window to close.
    pub token: u64,
    pub session: Session,
    /// The streams piped into the GUI, read while the window is open.
    pub readers: Readers,
    pub settings: WindowSettings,
    /// Requests back to the `gui run` call thread.
    pub calls: mpsc::Sender<CallRequest>,
    /// Draw in the terminal instead of showing the window.
    pub term: Option<TermLaunch>,
}

/// Where a `--term` window sends its frames and escape codes, and the cells
/// they cover.
pub struct TermLaunch {
    pub view: View,
    pub output: mpsc::Sender<Output>,
}

/// Messages to the GPUI main thread.
pub enum UiMessage {
    Launch(Box<Launch>),
    /// Close the window of this `gui run` (Ctrl-C in the shell).
    Close(u64),
    /// Terminal input or a new terminal size, for a `--term` window.
    Term(u64, TermMessage),
}

/// Why the `gui run` call thread couldn't give a window what it asked for.
/// Its text is what the window shows.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// A closure or command failed: the shell's error as one line, as
    /// [`error_text`] writes it.
    #[error("{0}")]
    Shell(String),
    /// The shell has no `nu-highlight` command to color Nushell source.
    #[error("the shell has no nu-highlight")]
    NoHighlighter,
    /// The call thread went away before it answered.
    #[error("the shell stopped answering")]
    Gone,
}

impl From<ShellError> for CallError {
    fn from(err: ShellError) -> Self {
        Self::Shell(error_text(&err))
    }
}

/// Requests from a window to its `gui run` call thread.
pub enum CallRequest {
    /// Evaluate a closure with `input` as `$in` and as its first argument.
    Eval {
        closure: Closure,
        input: Value,
        reply: oneshot::Sender<Result<Value, CallError>>,
    },
    /// Color Nushell source with the shell's own `nu-highlight`, which
    /// follows the user's `color_config`. The reply is the source with ANSI
    /// escapes.
    Highlight {
        source: String,
        reply: oneshot::Sender<Result<String, CallError>>,
    },
    /// Run `color_config` closures, each with its value as `$in`. The reply
    /// has one answer per pair, `None` where the closure failed.
    Colors {
        asks: Vec<(Closure, Value)>,
        reply: oneshot::Sender<Vec<Option<Value>>>,
    },
    /// The window closed; this is the record `gui run` returns.
    Done(Value),
    /// The window could not be opened.
    Failed(String),
    /// There is no GPU to draw the terminal's frames, and a normal window
    /// opens instead: give the terminal back.
    LeaveTerminal,
}

static UI: OnceLock<async_mpsc::UnboundedSender<UiMessage>> = OnceLock::new();
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// Called once by `main` before the plugin starts serving.
pub fn install_ui_channel(tx: async_mpsc::UnboundedSender<UiMessage>) {
    let _ = UI.set(tx);
}

/// A new id for a `gui run`.
pub fn next_token() -> u64 {
    NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)
}

fn send_ui(message: UiMessage) -> Result<(), String> {
    let tx = UI
        .get()
        .ok_or_else(|| "the GUI thread isn't running (is this the plugin binary?)".to_string())?;
    tx.unbounded_send(message)
        .map_err(|_| "the GUI thread has stopped".to_string())
}

/// Open a window for `session` and block until it closes. Returns the
/// state record the window ended with.
///
/// With a `terminal`, the window draws there instead of showing itself.
/// The terminal is put back when this returns, however the window closed.
pub fn run_window(
    engine: &EngineInterface,
    session: Session,
    readers: Readers,
    settings: WindowSettings,
    terminal: Option<(u64, Terminal)>,
    span: Span,
) -> Result<Value, LabeledError> {
    let (token, mut terminal) = match terminal {
        Some((token, terminal)) => (token, Some(terminal)),
        None => (next_token(), None),
    };
    let term = terminal.as_mut().and_then(|terminal| {
        let sink = Box::new(move |message: TermMessage| {
            let message = match message {
                // Raw mode turns Ctrl-C into a key; it closes the window,
                // as Ctrl-C in the shell does.
                TermMessage::Event(TermEvent::Interrupt) => UiMessage::Close(token),
                other => UiMessage::Term(token, other),
            };
            let _ = send_ui(message);
        });
        let view = terminal.view();
        terminal
            .start(sink)
            .ok()
            .map(|output| TermLaunch { view, output })
    });
    if term.is_none() {
        // Without its threads the terminal can't be drawn on.
        drop(terminal.take());
    }
    let (calls_tx, calls_rx) = mpsc::channel();
    let launch = Launch {
        token,
        session,
        readers,
        settings,
        calls: calls_tx,
        term,
    };
    send_ui(UiMessage::Launch(Box::new(launch)))
        .map_err(|msg| LabeledError::new("Can't open a window").with_label(msg, span))?;

    let mut close_sent = false;
    loop {
        match calls_rx.recv_timeout(Duration::from_millis(100)) {
            Ok(CallRequest::Eval {
                closure,
                input,
                reply,
            }) => {
                let result = eval(engine, closure, input, span);
                // The window may have closed meanwhile; then nobody waits.
                let _ = reply.send(result);
            }
            Ok(CallRequest::Highlight { source, reply }) => {
                // A preview that moved on to another file dropped the
                // receiver. Skipping its request keeps a run of selections
                // from queueing `nu-highlight` calls ahead of the hooks.
                if !reply.is_canceled() {
                    let _ = reply.send(nu_highlight(engine, source, span));
                }
            }
            Ok(CallRequest::Colors { asks, reply }) => {
                let answers = asks
                    .into_iter()
                    .map(|(closure, value)| eval(engine, closure, value, span).ok())
                    .collect();
                let _ = reply.send(answers);
            }
            Ok(CallRequest::Done(result)) => return Ok(result),
            Ok(CallRequest::Failed(msg)) => {
                return Err(LabeledError::new("Can't open a window").with_label(msg, span));
            }
            Ok(CallRequest::LeaveTerminal) => drop(terminal.take()),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !close_sent && engine.signals().interrupted() {
                    close_sent = true;
                    let _ = send_ui(UiMessage::Close(token));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(LabeledError::new("The window went away")
                    .with_label("the GUI closed without a result", span));
            }
        }
    }
}

/// Evaluate a hook or source closure: the state record (or source input)
/// is `$in` and, when the closure declares a parameter, its first argument.
///
/// # Arguments
///
/// * `engine` - the live `gui run` or `gui debug` call's engine
/// * `closure` - the hook or source closure
/// * `input` - the state record, or the source's input
/// * `span` - where errors point: the command's head
///
/// # Returns
///
/// What the closure returned.
///
/// # Errors
///
/// Returns `CallError::Shell` with the shell's error when the closure fails.
pub fn eval(
    engine: &EngineInterface,
    closure: Closure,
    input: Value,
    span: Span,
) -> Result<Value, CallError> {
    let closure = Spanned {
        item: closure,
        span,
    };
    Ok(engine.eval_closure(&closure, vec![input.clone()], Some(input))?)
}

/// `source` colored by the shell's `nu-highlight`, as text with ANSI
/// escapes.
///
/// # Errors
///
/// Returns `CallError::NoHighlighter` when the shell has no `nu-highlight`,
/// and `CallError::Shell` when looking it up or running it fails.
fn nu_highlight(engine: &EngineInterface, source: String, span: Span) -> Result<String, CallError> {
    let decl = engine
        .find_decl("nu-highlight")?
        .ok_or(CallError::NoHighlighter)?;
    let input = PipelineData::value(Value::string(source, span), None);
    Ok(engine
        .call_decl(decl, EvaluatedCall::new(span), input, true, false)
        .and_then(|out| out.into_value(span))
        .and_then(Value::into_string)?)
}

/// An error as one line: its message and labels.
pub fn error_text(err: &ShellError) -> String {
    let labeled = LabeledError::from_diagnostic(err);
    let labels: Vec<String> = labeled
        .labels
        .iter()
        .map(|l| l.text.clone())
        .filter(|t| !t.is_empty())
        .collect();
    if labels.is_empty() {
        labeled.msg
    } else {
        format!("{}: {}", labeled.msg, labels.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use nu_protocol::shell_error::generic::GenericError;
    use nu_protocol::{ShellError, Span};

    use super::CallError;

    #[test]
    fn call_errors_read_as_the_window_shows_them() {
        assert_eq!(CallError::Gone.to_string(), "the shell stopped answering");
        assert_eq!(
            CallError::NoHighlighter.to_string(),
            "the shell has no nu-highlight"
        );
        let err = ShellError::Generic(GenericError::new("Bad", "here", Span::test_data()));
        assert_eq!(CallError::from(err).to_string(), "Bad: here");
    }
}
