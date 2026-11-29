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
use crate::term::{Output, TermEvent, TermMessage, Terminal, View};

/// What the window should look like.
#[derive(Debug, Clone)]
pub struct WindowSettings {
    pub title: String,
    /// Logical pixels; `None` picks a size from the content.
    pub size: Option<(f32, f32)>,
    pub theme: ThemeChoice,
    pub font_size: f32,
    pub refresh: Option<Duration>,
    /// Render the window to this PNG and close it.
    pub snapshot: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    Light,
    Dark,
    /// Follow the OS appearance.
    System,
}

/// A window to open.
pub struct Launch {
    /// Unique per `gui run`, so the call thread can ask for this window to close.
    pub token: u64,
    pub session: Session,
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

/// Requests from a window to its `gui run` call thread.
pub enum CallRequest {
    /// Evaluate a closure with `input` as `$in` and as its first argument.
    Eval {
        closure: Closure,
        input: Value,
        reply: oneshot::Sender<Result<Value, String>>,
    },
    /// Color Nushell source with the shell's own `nu-highlight`, which
    /// follows the user's `color_config`. The reply is the source with ANSI
    /// escapes.
    Highlight {
        source: String,
        reply: oneshot::Sender<Result<String, String>>,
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
                let _ = reply.send(nu_highlight(engine, source, span));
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
pub fn eval(
    engine: &EngineInterface,
    closure: Closure,
    input: Value,
    span: Span,
) -> Result<Value, String> {
    let closure = Spanned {
        item: closure,
        span,
    };
    engine
        .eval_closure(&closure, vec![input.clone()], Some(input))
        .map_err(|err| error_text(&err))
}

/// `source` colored by the shell's `nu-highlight`.
fn nu_highlight(engine: &EngineInterface, source: String, span: Span) -> Result<String, String> {
    let decl = engine
        .find_decl("nu-highlight")
        .map_err(|err| error_text(&err))?
        .ok_or_else(|| "the shell has no nu-highlight".to_string())?;
    let input = PipelineData::value(Value::string(source, span), None);
    engine
        .call_decl(decl, EvaluatedCall::new(span), input, true, false)
        .and_then(|out| out.into_value(span))
        .and_then(Value::into_string)
        .map_err(|err| error_text(&err))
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
