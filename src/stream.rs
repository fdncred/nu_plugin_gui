//! Streams piped into builders, kept unread until `gui run` shows them, as
//! the `tui` commands keep theirs.
//!
//! A builder never reads a stream. It keeps it here under a [`StreamId`]
//! that rides in the `gui` value it returns, and returns at once, so
//! `1.. | each { sleep 1sec } | gui log` builds instantly and `gui run` shows
//! each row as it is produced. A stream piped into a builder inside a child
//! list (`[(ls | gui table)]`) rides in that child's widgets.
//!
//! Plugin custom values are copied, not shared, so a kept stream is counted:
//! each `gui` value the plugin hands the engine that names it adds one, and
//! the engine's drop notification for that value takes one away. At zero
//! the stream goes, and with it the engine's side of the pipe. Nushell stops
//! an idle plugin and cancels its calls' input streams once they return, so
//! the plugin turns that off while it keeps any stream.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use nu_plugin::EngineInterface;
use nu_protocol::{ListStream, PipelineData, ShellError, Span, Value};

use crate::model::GuiApp;
use crate::model::app::{MAX_ROWS, StreamId, trim_front};

/// Rows the reader threads may run ahead of the window before they block,
/// and the most one poll hands over, so a fast stream can't hold up a frame.
const CHANNEL_CAPACITY: usize = 8192;

/// What a kept stream holds.
enum Source {
    /// Not read yet.
    Stream(ListStream),
    /// The newest rows of a stream an earlier window read to its end, for
    /// the next window that shows the same `gui` value.
    Replay(Vec<Value>),
}

/// A kept stream and the number of `gui` values the engine holds that name
/// it. `source` is `None` while a window reads it, and stays so if the
/// window closed before the stream ended.
struct Entry {
    source: Option<Source>,
    refs: usize,
}

#[derive(Default)]
struct Kept {
    entries: HashMap<StreamId, Entry>,
    next: u64,
    /// Whether the plugin told the engine to keep it running.
    gc_off: bool,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn kept() -> MutexGuard<'static, Option<Kept>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keep `stream`, if any, in `app`, count the `gui` value about to go to
/// the engine, and turn plugin garbage collection off while streams are
/// kept. Every command that returns a `gui` value returns it through here.
///
/// # Errors
///
/// When the engine can't be told to keep the plugin running.
pub fn finish(
    engine: &EngineInterface,
    mut app: GuiApp,
    stream: Option<ListStream>,
    span: Span,
) -> Result<PipelineData, ShellError> {
    let mut guard = kept();
    let kept = guard.get_or_insert_with(Kept::default);
    if let Some(stream) = stream {
        kept.next += 1;
        let id = StreamId::new(kept.next);
        kept.entries.insert(
            id,
            Entry {
                source: Some(Source::Stream(stream)),
                refs: 0,
            },
        );
        app.stream = Some(id);
    }
    for id in app.stream_ids() {
        if let Some(entry) = kept.entries.get_mut(&id) {
            entry.refs += 1;
        }
    }
    // Set while the lock is held, so this and a drop's call reach the
    // engine in the order the stash changed.
    if !kept.entries.is_empty() && !kept.gc_off {
        engine.set_gc_disabled(true)?;
        kept.gc_off = true;
    }
    Ok(app.into_pipeline(span))
}

/// The engine dropped a `gui` value: forget its streams once no `gui`
/// value names them, and let the plugin stop again once none are kept.
///
/// # Errors
///
/// When the engine can't be told.
pub fn dropped(engine: &EngineInterface, app: &GuiApp) -> Result<(), ShellError> {
    let mut guard = kept();
    let Some(kept) = guard.as_mut() else {
        return Ok(());
    };
    for id in app.stream_ids() {
        let gone = kept.entries.get_mut(&id).is_some_and(|entry| {
            entry.refs = entry.refs.saturating_sub(1);
            entry.refs == 0
        });
        if gone {
            kept.entries.remove(&id);
        }
    }
    if kept.entries.is_empty() && kept.gc_off {
        engine.set_gc_disabled(false)?;
        kept.gc_off = false;
    }
    Ok(())
}

/// What a window reads a kept stream from: the stream itself, taken so it
/// is read once, or a copy of the rows an earlier window read.
fn take(id: StreamId) -> Option<Source> {
    let mut guard = kept();
    let entry = guard.as_mut()?.entries.get_mut(&id)?;
    match entry.source.as_ref()? {
        Source::Replay(rows) => Some(Source::Replay(rows.clone())),
        Source::Stream(_) => entry.source.take(),
    }
}

/// Keep the newest rows of a stream read to its end, for later windows.
fn keep_rows(id: StreamId, rows: Vec<Value>) {
    if let Some(entry) = kept().as_mut().and_then(|k| k.entries.get_mut(&id)) {
        entry.source = Some(Source::Replay(rows));
    }
}

enum Message {
    Row(Value),
    Done,
}

/// A stream being read on its own thread.
struct Reader {
    /// The widgets whose own data it fills; empty for the shared data.
    owners: Vec<String>,
    done: bool,
}

/// Every stream a window reads: the one piped into the first builder, and
/// any piped into a child list. Dropping it stops them: each thread ends
/// when it next has a row, and its stream goes with it.
pub struct Readers {
    readers: Vec<Reader>,
    /// Rows from every reader thread, tagged with the reader's index.
    rx: Receiver<(usize, Message)>,
}

impl Readers {
    /// Start reading each stream `app` names, and `direct`, a stream piped
    /// straight into `gui run` or `gui debug`, which fills the shared data.
    pub fn open(app: &GuiApp, direct: Option<ListStream>) -> Self {
        // One reader per stream: a child's stream fills each of its roots.
        let mut feeds: Vec<(Option<StreamId>, Vec<String>)> = Vec::new();
        if let Some(id) = app.stream {
            feeds.push((Some(id), Vec::new()));
        }
        for w in app.iter() {
            let Some(id) = w.stream else {
                continue;
            };
            match feeds.iter_mut().find(|(f, _)| *f == Some(id)) {
                Some((_, owners)) => owners.push(w.id.clone()),
                None => feeds.push((Some(id), vec![w.id.clone()])),
            }
        }
        let (tx, rx) = mpsc::sync_channel(CHANNEL_CAPACITY);
        let mut readers = Vec::new();
        let sources = feeds
            .into_iter()
            .filter_map(|(id, owners)| Some((id, owners, take(id?)?)))
            .chain(direct.map(|stream| (None, Vec::new(), Source::Stream(stream))));
        for (id, owners, source) in sources {
            let started = spawn_reader(readers.len(), id, source, tx.clone());
            readers.push(Reader {
                owners,
                done: !started,
            });
        }
        Self { readers, rx }
    }

    /// Whether any stream is still producing.
    pub fn is_live(&self) -> bool {
        self.readers.iter().any(|r| !r.done)
    }

    /// Hand the rows that have arrived to `append`, with the widgets they
    /// belong to (empty for the shared data). Waits up to `wait` for the
    /// first one.
    pub fn poll(&mut self, wait: Duration, mut append: impl FnMut(&[String], Vec<Value>)) {
        let first = match self.rx.recv_timeout(wait) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => return,
            Err(RecvTimeoutError::Disconnected) => {
                // Every thread ended, one that panicked included.
                for reader in &mut self.readers {
                    reader.done = true;
                }
                return;
            }
        };
        let mut batches: Vec<Vec<Value>> = vec![Vec::new(); self.readers.len()];
        let arrived = std::iter::once(first).chain(std::iter::from_fn(|| self.rx.try_recv().ok()));
        for (index, message) in arrived.take(CHANNEL_CAPACITY) {
            match message {
                Message::Row(value) => {
                    if let Some(batch) = batches.get_mut(index) {
                        batch.push(value);
                    }
                }
                Message::Done => {
                    if let Some(reader) = self.readers.get_mut(index) {
                        reader.done = true;
                    }
                }
            }
        }
        for (reader, rows) in self.readers.iter().zip(batches) {
            if !rows.is_empty() {
                append(&reader.owners, rows);
            }
        }
    }
}

/// Read `source` on a thread of its own, sending its rows tagged with
/// `index`. A kept stream read to its end leaves its newest rows under
/// `id` for later windows.
///
/// # Returns
///
/// Whether the thread started.
fn spawn_reader(
    index: usize,
    id: Option<StreamId>,
    source: Source,
    tx: SyncSender<(usize, Message)>,
) -> bool {
    thread::Builder::new()
        .name("nu-gui-stream".into())
        .spawn(move || {
            let (rows, mut kept): (Box<dyn Iterator<Item = Value> + Send>, _) = match source {
                Source::Stream(stream) => (Box::new(stream.into_iter()), id.map(|_| Vec::new())),
                Source::Replay(rows) => (Box::new(rows.into_iter()), None),
            };
            for row in rows {
                if let Some(kept) = &mut kept {
                    kept.push(row.clone());
                    trim_front(kept, MAX_ROWS);
                }
                if tx.send((index, Message::Row(row))).is_err() {
                    return;
                }
            }
            // Kept before `Done`, so a window that saw the stream end has
            // left its rows for the next one.
            if let (Some(id), Some(kept)) = (id, kept) {
                keep_rows(id, kept);
            }
            let _ = tx.send((index, Message::Done));
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use nu_protocol::Signals;

    use super::*;

    fn ints(range: std::ops::Range<i64>) -> Vec<Value> {
        range.map(Value::test_int).collect()
    }

    fn keep(rows: Vec<Value>) -> StreamId {
        let stream = ListStream::new(rows.into_iter(), Span::test_data(), Signals::empty());
        let mut guard = kept();
        let kept = guard.get_or_insert_with(Kept::default);
        kept.next += 1;
        let id = StreamId::new(kept.next);
        let source = Some(Source::Stream(stream));
        kept.entries.insert(id, Entry { source, refs: 1 });
        id
    }

    /// Every row the readers hand over, with the widgets it went to.
    fn read_all(readers: &mut Readers) -> Vec<(Vec<String>, Value)> {
        let mut got = Vec::new();
        while readers.is_live() {
            readers.poll(Duration::from_secs(1), |owners, rows| {
                got.extend(rows.into_iter().map(|row| (owners.to_vec(), row)));
            });
        }
        got
    }

    #[test]
    fn a_kept_stream_read_to_its_end_replays_in_the_next_window() {
        let mut app = GuiApp::new();
        app.stream = Some(keep(ints(0..3)));
        let first = read_all(&mut Readers::open(&app, None));
        let shared = ints(0..3).into_iter().map(|row| (Vec::new(), row));
        assert_eq!(first, shared.collect::<Vec<_>>());
        let again = read_all(&mut Readers::open(&app, None));
        assert_eq!(again, first);
    }

    #[test]
    fn a_stream_piped_into_a_child_fills_its_widget() {
        let mut app = GuiApp::new();
        let mut table = crate::model::Widget::new(
            "t".into(),
            false,
            crate::model::widget::Kind::Table(Default::default()),
        );
        table.stream = Some(keep(ints(0..2)));
        app.push(table);
        let got = read_all(&mut Readers::open(&app, None));
        let owned = ints(0..2)
            .into_iter()
            .map(|row| (vec!["t".to_string()], row));
        assert_eq!(got, owned.collect::<Vec<_>>());
    }

    #[test]
    fn a_direct_stream_fills_the_shared_data_until_it_ends() {
        let stream = ListStream::new(ints(0..5).into_iter(), Span::test_data(), Signals::empty());
        let got = read_all(&mut Readers::open(&GuiApp::new(), Some(stream)));
        let shared = ints(0..5).into_iter().map(|row| (Vec::new(), row));
        assert_eq!(got, shared.collect::<Vec<_>>());
    }
}
