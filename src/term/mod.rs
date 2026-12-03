//! `gui run --term`: the GUI drawn inside the terminal.
//!
//! This module is the terminal side; `ui::term` is the GPUI side, a window
//! whose frames GPUI renders offscreen. Frames come here and are drawn with
//! the kitty graphics protocol or as sixel images, and mouse and key input
//! read from the terminal goes back to the window. Three threads share the
//! work:
//!
//! - the `gui run` call thread holds the [`Terminal`] for the whole run.
//!   Dropping it puts the terminal back as it was.
//! - a reader thread turns terminal bytes into [`TermEvent`]s.
//! - a writer thread encodes frames and writes them, newest first.
//!
//! [`Terminal::open`] fails, and `gui run` opens a normal window instead,
//! when there is no terminal or it shows neither kind of image.

pub mod input;
mod kitty;
mod sixel;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub use input::TermEvent;
use nu_plugin::EngineInterface;

#[cfg(unix)]
use unix::Tty;
#[cfg(windows)]
use windows::Tty;

/// What the terminal answered when asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    /// It took a kitty graphics query.
    pub kitty: bool,
    /// Its device attributes include sixel (extension 4).
    pub sixel: bool,
    /// It read a kitty image from a temporary file, so it runs on this
    /// machine and frames can skip PNG and base64.
    pub temp_files: bool,
    /// It edited part of a kitty image's frame (`a=f`), so a frame can send
    /// only the pixels that changed.
    pub frame_edits: bool,
    /// One cell, width and height in the terminal's pixels.
    pub cell: Option<(u32, u32)>,
    /// Its background color, when it reports one.
    pub background: Option<[u8; 3]>,
    /// It reports the mouse in pixels (SGR-Pixels, mode 1016).
    pub pixel_mouse: bool,
    /// It has the kitty keyboard protocol, which can carry Cmd chords.
    pub kitty_keys: bool,
}

/// A terminal's size in cells, and one cell's pixels when it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSize {
    pub columns: u32,
    pub rows: u32,
    pub cell: Option<(u32, u32)>,
}

/// How frames reach the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Kitty { temp_files: bool, frame_edits: bool },
    Sixel { background: Option<[u8; 3]> },
}

/// The cells the GUI covers: the whole screen for kitty, which scales an
/// image to the cells it's placed on, and all but the last row for sixel,
/// whose images would otherwise scroll the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub columns: u32,
    pub rows: u32,
    /// One cell in the terminal's pixels.
    pub cell: (u32, u32),
    /// Mouse positions come in the terminal's pixels instead of cells.
    pub pixel_mouse: bool,
}

impl View {
    fn new(
        columns: u32,
        rows: u32,
        cell: (u32, u32),
        protocol: Protocol,
        pixel_mouse: bool,
    ) -> Option<View> {
        let rows = match protocol {
            Protocol::Kitty { .. } => rows,
            Protocol::Sixel { .. } => rows.saturating_sub(1),
        };
        (columns > 0 && rows > 0 && cell.0 > 0 && cell.1 > 0).then_some(View {
            columns,
            rows,
            cell,
            pixel_mouse,
        })
    }

    /// The view's size in the terminal's pixels.
    pub fn pixels(&self) -> (u32, u32) {
        (self.columns * self.cell.0, self.rows * self.cell.1)
    }

    /// The window's scale factor: terminal pixels per GPUI logical pixel.
    ///
    /// Terminals report cells in screen pixels and don't say how many make a
    /// point. A cell 24 pixels or taller is a normal font on a 2× display;
    /// a shorter one is 1×. Either way frames come out at the terminal's own
    /// pixel size, so nothing is scaled twice.
    pub fn scale(&self) -> f32 {
        if self.cell.1 >= 24 { 2.0 } else { 1.0 }
    }

    /// The window's size in GPUI's logical pixels.
    pub fn logical_size(&self) -> (f32, f32) {
        let (width, height) = self.pixels();
        let scale = self.scale();
        (width as f32 / scale, height as f32 / scale)
    }
}

/// One rendered frame, RGBA rows top to bottom.
pub struct Frame {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub view: View,
}

/// What the window sends the terminal.
pub enum Output {
    /// Drawn in place of the last frame. Frames that queue up while one is
    /// being written are skipped for the newest.
    Frame(Frame),
    /// Escape codes written as they are, in order, such as a pointer shape.
    Codes(String),
}

/// What the reader thread reports.
#[derive(Debug, Clone, PartialEq)]
pub enum TermMessage {
    Event(TermEvent),
    /// The terminal changed size; the window should follow.
    Resize(View),
}

/// Receives reader messages on the reader thread.
pub type Sink = Box<dyn Fn(TermMessage) + Send>;

/// How long to wait for the terminal to answer the probe. Terminals answer
/// in a few milliseconds; only one that ignores the device-attributes
/// query waits this long.
const PROBE_TIMEOUT: Duration = Duration::from_millis(1000);

/// How long a lone `ESC` waits for the rest of a sequence before it counts
/// as the Escape key.
const ESCAPE_WAIT: Duration = Duration::from_millis(30);

/// How often the reader checks the terminal's size.
const RESIZE_POLL: Duration = Duration::from_millis(250);

/// Kitty graphics query. The frame edit probe and the temporary file query
/// follow it, when they go out.
const KITTY_QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// Cell size, background color, whether the terminal knows SGR-Pixels mouse
/// reports (DECRQM for mode 1016), and its kitty keyboard protocol flags.
const QUERY: &[u8] = b"\x1b[16t\x1b]11;?\x1b\\\x1b[?1016$p\x1b[?u";

/// Device attributes, the last query.
const DEVICE_ATTRIBUTES: &[u8] = b"\x1b[c";

/// Everything `open` asks, in order: the kitty graphics queries (`kitty`,
/// empty when they don't go out), the rest, and device attributes last,
/// since every terminal answers that one.
fn query(kitty: &[u8]) -> Vec<u8> {
    [kitty, QUERY, DEVICE_ATTRIBUTES].concat()
}

/// Alternate screen, hidden cursor, a clear screen, mouse reporting of every
/// motion (1003) in SGR form (1006), bracketed paste (2004) and focus reports
/// (1004). [`PIXEL_MOUSE`] follows when the terminal can report pixels.
const ENTER: &str = "\x1b[?1049h\x1b[?25l\x1b[2J\x1b[?1003h\x1b[?1006h\x1b[?2004h\x1b[?1004h";

/// SGR mouse reports in pixels rather than cells. A cell can be taller than
/// a checkbox, so cell positions can miss small controls.
const PIXEL_MOUSE: &str = "\x1b[?1016h";

/// The kitty keyboard protocol's first flag pushed for the alternate screen:
/// keys with Ctrl, Alt or Cmd held, and Escape, come as `CSI code ; mods u`.
/// [`KEYS_OFF`] pops it before the screen goes back; each screen keeps its
/// own flags.
const KEYS_ON: &str = "\x1b[>1u";
const KEYS_OFF: &str = "\x1b[<u";

/// Everything [`ENTER`] turned on, off again, and the default pointer back.
const LEAVE: &str = "\x1b]22;default\x1b\\\x1b[?1004l\x1b[?2004l\x1b[?1016l\x1b[?1006l\x1b[?1003l\x1b[?25h\x1b[?1049l";

/// Synchronized output: the terminal shows what comes between these at once,
/// so a frame never shows half replaced. Terminals without it ignore them.
const SYNC_BEGIN: &str = "\x1b[?2026h";
const SYNC_END: &str = "\x1b[?2026l";

/// Clears the screen, so a frame at a new size leaves nothing of the old one.
const CLEAR: &str = "\x1b[2J";

/// The start of a frame: its synchronized update, a clear when the view
/// changed size, and the cursor at the top left.
///
/// tmux 3.8 never shows a sixel image drawn in the same synchronized update
/// as a clear, so a sixel frame clears before its update starts. A kitty
/// frame clears inside it, so a live resize doesn't flash.
fn frame_start(protocol: Protocol, resized: bool) -> String {
    let (before, within) = match (protocol, resized) {
        (_, false) => ("", ""),
        (Protocol::Kitty { .. }, true) => ("", CLEAR),
        (Protocol::Sixel { .. }, true) => (CLEAR, ""),
    };
    [before, SYNC_BEGIN, within, "\x1b[H"].concat()
}

/// The terminal, taken over for one `gui run --term`.
pub struct Terminal {
    tty: Tty,
    protocol: Protocol,
    view: View,
    background: Option<[u8; 3]>,
    /// The kitty keyboard protocol is on.
    kitty_keys: bool,
    /// The kitty image id every frame replaces.
    image_id: u32,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Terminal {
    /// Ask the terminal what it can draw and take it over: raw mode, the
    /// alternate screen and mouse reporting.
    ///
    /// # Errors
    ///
    /// Fails when there is no terminal, it doesn't answer, or it shows
    /// neither kitty nor sixel images. Nothing about the terminal has
    /// changed then.
    pub fn open(engine: &EngineInterface, token: u64) -> Result<Terminal, String> {
        let mut tty = Tty::open(engine)?;
        let mut kitty_query = Vec::new();
        let probe_file = if tty.asks_kitty() {
            kitty_query.extend_from_slice(KITTY_QUERY);
            if let Some(probe) = kitty::frame_edit_probe() {
                kitty_query.extend_from_slice(probe.as_bytes());
            }
            tty.temp_file_query(&mut kitty_query)
        } else {
            None
        };
        tty.write(&query(&kitty_query))?;
        let replies = read_replies(&mut tty)?;
        if let Some(path) = probe_file
            && path.exists()
        {
            // The terminal didn't take it. It's our own file from above.
            let _ = std::fs::remove_file(path);
        }
        if device_attributes(&replies).is_none() {
            return Err("the terminal didn't answer".into());
        }
        let mut caps = parse(&replies);
        tty.adjust_caps(&mut caps);
        let WindowSize {
            columns,
            rows,
            cell: pixel_cell,
        } = tty.size()?;
        let cell = caps
            .cell
            .or(pixel_cell)
            .ok_or("the terminal didn't say how big its cells are")?;
        let protocol = if caps.kitty {
            Protocol::Kitty {
                temp_files: caps.temp_files,
                frame_edits: caps.frame_edits,
            }
        } else if caps.sixel {
            Protocol::Sixel {
                background: caps.background,
            }
        } else {
            return Err("the terminal shows neither kitty graphics nor sixel images".into());
        };
        let view = View::new(columns, rows, cell, protocol, caps.pixel_mouse)
            .ok_or("the terminal is too small to draw in")?;
        tty.write(ENTER.as_bytes())?;
        if caps.pixel_mouse {
            tty.write(PIXEL_MOUSE.as_bytes())?;
        }
        if caps.kitty_keys {
            tty.write(KEYS_ON.as_bytes())?;
        }
        kitty::sweep_temp_files();
        Ok(Terminal {
            tty,
            protocol,
            view,
            background: caps.background,
            kitty_keys: caps.kitty_keys,
            image_id: 0x6e75_0000 | (token & 0xffff) as u32,
            stop: Arc::new(AtomicBool::new(false)),
            threads: Vec::new(),
        })
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn protocol(&self) -> Protocol {
        self.protocol
    }

    /// The terminal's background color, when it said.
    pub fn background(&self) -> Option<[u8; 3]> {
        self.background
    }

    /// Start the reader and writer threads. Reader messages go to `sink`;
    /// what is sent on the returned channel goes to the terminal.
    ///
    /// # Errors
    ///
    /// Fails when the terminal's handles can't be shared with the threads.
    pub fn start(&mut self, sink: Sink) -> Result<mpsc::Sender<Output>, String> {
        let (output_tx, output_rx) = mpsc::channel();
        let mut out = self.tty.writer()?;
        let protocol = self.protocol;
        let id = self.image_id;
        let stop = self.stop.clone();
        self.threads.push(std::thread::spawn(move || {
            write_output(&mut out, protocol, id, &output_rx, &stop);
        }));

        let mut reader = self.tty.reader()?;
        let stop = self.stop.clone();
        let mut view = self.view;
        let protocol = self.protocol;
        let kitty_keys = self.kitty_keys;
        self.threads.push(std::thread::spawn(move || {
            let mut parser = input::Parser::new(kitty_keys);
            let mut buf = Vec::new();
            let mut checked = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let wait = if parser.has_pending() {
                    ESCAPE_WAIT
                } else {
                    Duration::from_millis(100)
                };
                buf.clear();
                match reader.read(wait, &mut buf) {
                    Ok(true) => {
                        for event in parser.feed(&buf) {
                            sink(TermMessage::Event(event));
                        }
                    }
                    Ok(false) => {
                        for event in parser.flush() {
                            sink(TermMessage::Event(event));
                        }
                    }
                    Err(_) => break,
                }
                if checked.elapsed() >= RESIZE_POLL {
                    checked = Instant::now();
                    if let Ok(size) = reader.size() {
                        let cell = size.cell.unwrap_or(view.cell);
                        if let Some(next) =
                            View::new(size.columns, size.rows, cell, protocol, view.pixel_mouse)
                            && next != view
                        {
                            view = next;
                            sink(TermMessage::Resize(next));
                        }
                    }
                }
            }
        }));
        Ok(output_tx)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        let mut leave = String::new();
        if matches!(self.protocol, Protocol::Kitty { .. }) {
            leave.push_str(&kitty::delete(self.image_id));
        }
        if self.kitty_keys {
            leave.push_str(KEYS_OFF);
        }
        leave.push_str(LEAVE);
        let _ = self.tty.write(leave.as_bytes());
    }
}

/// Read until the device attributes arrive or the time is up.
fn read_replies(tty: &mut Tty) -> Result<Vec<u8>, String> {
    let mut reader = tty.reader()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut replies = Vec::new();
    while device_attributes(&replies).is_none() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || !reader.read(left, &mut replies)? {
            break;
        }
    }
    Ok(replies)
}

/// Write to the terminal until told to stop. Frames that queued up while
/// one was being written are skipped for the newest; escape codes all go
/// out, in order. Where the terminal edits kitty images, a frame the size
/// of the last one sends only the rectangle that changed, or nothing.
fn write_output(
    out: &mut impl std::io::Write,
    protocol: Protocol,
    id: u32,
    output: &mpsc::Receiver<Output>,
    stop: &AtomicBool,
) {
    let mut last_view = None;
    // The last frame written, kept to compare with only when it can help.
    let keep_frames = matches!(
        protocol,
        Protocol::Kitty {
            frame_edits: true,
            ..
        }
    );
    let mut last_frame: Option<Frame> = None;
    loop {
        let first = match output.recv_timeout(Duration::from_millis(100)) {
            Ok(first) => first,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let mut text = String::new();
        let mut frame = None;
        for item in std::iter::once(first).chain(output.try_iter()) {
            match item {
                Output::Codes(codes) => text.push_str(&codes),
                Output::Frame(newer) => frame = Some(newer),
            }
        }
        if let Some(frame) = frame {
            let change = last_frame
                .as_ref()
                .filter(|last| {
                    (last.view, last.width, last.height) == (frame.view, frame.width, frame.height)
                })
                .map(|last| kitty::changed(&last.rgba, &frame.rgba, frame.width));
            // `Some(None)` is a frame with the last one's pixels: nothing to draw.
            if change != Some(None) {
                let mut drawn = frame_start(protocol, last_view != Some(frame.view));
                last_view = Some(frame.view);
                let encoded = match (protocol, change.flatten()) {
                    (Protocol::Kitty { temp_files, .. }, Some(rect)) => {
                        kitty::frame_edit(&frame, rect, id, temp_files, &mut drawn)
                    }
                    (Protocol::Kitty { temp_files, .. }, None) => {
                        kitty::frame(&frame, id, temp_files, &mut drawn)
                    }
                    (Protocol::Sixel { background }, _) => {
                        sixel::frame(&frame, background, &mut drawn)
                    }
                };
                if encoded.is_ok() {
                    drawn.push_str(SYNC_END);
                    text.push_str(&drawn);
                    if keep_frames {
                        last_frame = Some(frame);
                    }
                }
            }
        }
        if text.is_empty() {
            continue;
        }
        if out
            .write_all(text.as_bytes())
            .and_then(|()| out.flush())
            .is_err()
        {
            return;
        }
    }
}

/// The capabilities in the terminal's answers.
fn parse(replies: &[u8]) -> Caps {
    let text = String::from_utf8_lossy(replies);
    Caps {
        kitty: kitty::answered_ok(&text, 31),
        temp_files: kitty::answered_ok(&text, 33),
        frame_edits: kitty::edits_frames(&text),
        sixel: device_attributes(replies).is_some_and(|params| {
            params
                .split(|byte| *byte == b';')
                .any(|param| param == b"4")
        }),
        cell: report(&text, "\x1b[6;").map(|(height, width)| (width, height)),
        background: background(&text),
        // DECRPM: 1 or 2 means the mode exists (set or reset); 0 and 4 don't help.
        pixel_mouse: text.contains("\x1b[?1016;1$y") || text.contains("\x1b[?1016;2$y"),
        kitty_keys: private_reply(replies, b'u').is_some(),
    }
}

/// The two numbers in an XTWINOPS answer, `CSI <prefix> a ; b t`.
fn report(text: &str, prefix: &str) -> Option<(u32, u32)> {
    let start = text.find(prefix)? + prefix.len();
    let rest = &text[start..];
    let (a, b) = rest[..rest.find('t')?].split_once(';')?;
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0 && b > 0).then_some((a, b))
}

/// The color in an OSC 11 answer, `OSC 11 ; rgb:RRRR/GGGG/BBBB`.
fn background(text: &str) -> Option<[u8; 3]> {
    let start = text.find("\x1b]11;rgb:")? + "\x1b]11;rgb:".len();
    let rest = &text[start..];
    let end = rest.find(['\x1b', '\x07'])?;
    let mut channels = rest[..end].split('/').map(|hex| {
        let value = u32::from_str_radix(hex, 16).ok()?;
        let max = (1u32 << (4 * hex.len() as u32)) - 1;
        Some((value * 255 / max.max(1)) as u8)
    });
    Some([channels.next()??, channels.next()??, channels.next()??])
}

/// The parameters of the primary device attributes, `CSI ? … c`.
fn device_attributes(replies: &[u8]) -> Option<&[u8]> {
    private_reply(replies, b'c')
}

/// The numeric parameters of the first `CSI ? … last` reply.
fn private_reply(replies: &[u8], last: u8) -> Option<&[u8]> {
    replies.windows(3).enumerate().find_map(|(start, window)| {
        if window != b"\x1b[?" {
            return None;
        }
        let params = &replies[start + 3..];
        let end = params
            .iter()
            .position(|byte| !(byte.is_ascii_digit() || *byte == b';'))?;
        (params[end] == last).then_some(&params[..end])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rex_answers() {
        let caps = parse(b"\x1b_Gi=31;OK\x1b\\\x1b[6;16;8t\x1b[?62;22c");
        assert!(caps.kitty);
        assert!(!caps.sixel);
        assert_eq!(caps.cell, Some((8, 16)));
        assert_eq!(caps.background, None);
    }

    #[test]
    fn reads_sixel_and_background() {
        let caps = parse(b"\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\\x1b[?62;4;22c");
        assert!(!caps.kitty);
        assert!(caps.sixel);
        assert_eq!(caps.background, Some([0x1e, 0x1e, 0x2e]));
    }

    #[test]
    fn reads_kitty_keyboard_support() {
        // Rex's answers, flags 0 before anything is pushed.
        let caps = parse(b"\x1b[?0u\x1b[?62;22c");
        assert!(caps.kitty_keys);
        assert_eq!(
            device_attributes(b"\x1b[?0u\x1b[?62;22c"),
            Some(&b"62;22"[..])
        );
        assert!(!parse(b"\x1b[?62;22c").kitty_keys);
    }

    #[test]
    fn reads_pixel_mouse_support() {
        assert!(parse(b"\x1b[?1016;2$y\x1b[?62c").pixel_mouse);
        assert!(!parse(b"\x1b[?1016;0$y\x1b[?62c").pixel_mouse);
        assert!(!parse(b"\x1b[?62c").pixel_mouse);
    }

    #[test]
    fn without_kitty_the_query_holds_no_kitty_command() {
        // tmux takes a kitty command for its window title, so none may go
        // out when the kitty queries are left out.
        let plain = query(&[]);
        assert!(!plain.windows(3).any(|bytes| bytes == b"\x1b_G"));
        assert!(plain.ends_with(DEVICE_ATTRIBUTES));
        assert!(query(KITTY_QUERY).starts_with(KITTY_QUERY));
    }

    #[test]
    fn sixel_clears_before_its_synchronized_update() {
        let kitty = Protocol::Kitty {
            temp_files: false,
            frame_edits: false,
        };
        let sixel = Protocol::Sixel { background: None };
        assert_eq!(frame_start(kitty, false), "\x1b[?2026h\x1b[H");
        assert_eq!(frame_start(sixel, false), "\x1b[?2026h\x1b[H");
        assert_eq!(frame_start(kitty, true), "\x1b[?2026h\x1b[2J\x1b[H");
        assert_eq!(frame_start(sixel, true), "\x1b[2J\x1b[?2026h\x1b[H");
    }

    #[test]
    fn sixel_view_leaves_the_last_row() {
        let kitty = Protocol::Kitty {
            temp_files: true,
            frame_edits: false,
        };
        let sixel = Protocol::Sixel { background: None };
        let rows = |p| View::new(80, 24, (8, 16), p, false).map(|v| v.rows);
        assert_eq!(rows(kitty), Some(24));
        assert_eq!(rows(sixel), Some(23));
        assert_eq!(View::new(80, 1, (8, 16), sixel, false), None);
    }

    #[test]
    fn tall_cells_mean_a_2x_display() {
        let kitty = Protocol::Kitty {
            temp_files: true,
            frame_edits: false,
        };
        let small = View::new(100, 50, (8, 16), kitty, false).expect("view");
        assert_eq!((small.scale(), small.logical_size()), (1.0, (800.0, 800.0)));
        // Rex's cells on a Retina display.
        let rex = View::new(147, 45, (21, 42), kitty, false).expect("view");
        assert_eq!((rex.scale(), rex.logical_size()), (2.0, (1543.5, 945.0)));
    }
}
