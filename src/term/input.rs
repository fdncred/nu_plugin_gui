//! Terminal input bytes to key and mouse events.
//!
//! The terminal is in raw mode with SGR mouse reporting on, so everything
//! arrives as bytes: text as UTF-8, special keys as escape sequences, and
//! the mouse as `ESC [ < b ; x ; y M` (press or motion) or `m` (release).
//! Windows consoles in virtual-terminal input mode send the same sequences.
//!
//! A read can end in the middle of a sequence, so the parser keeps what it
//! hasn't finished. A lone `ESC` is ambiguous until more bytes arrive or the
//! reader gives up waiting and calls [`Parser::flush`].
//!
//! In terminals with the kitty keyboard protocol, keys with Ctrl, Alt or Cmd
//! held, and Escape, come as `ESC [ code ; mods u` instead, with Cmd among
//! the modifiers.

/// Modifier keys held during an event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    /// Cmd on macOS, the Windows or Super key elsewhere. Only the kitty
    /// keyboard protocol reports it.
    pub platform: bool,
}

/// A key press, with GPUI's names for keys: `enter`, `up`, `pageup`, `a`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub name: String,
    /// The text the key types, for text fields. `None` for keys that type
    /// nothing, such as arrows or a key with Ctrl held.
    pub text: Option<String>,
    pub mods: Mods,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Press(Button),
    Release(Button),
    /// The pointer moved, with a button held when it's a drag.
    Move(Option<Button>),
    /// Wheel notches: positive `dy` scrolls down, positive `dx` right.
    Scroll {
        dx: i8,
        dy: i8,
    },
}

/// A mouse event, counted from 0 at the top left: in cells, or in the
/// terminal's pixels when SGR-Pixels reporting (mode 1016) is on. The
/// report itself looks the same either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub x: u32,
    pub y: u32,
    pub mods: Mods,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermEvent {
    Key(Key),
    Mouse(Mouse),
    /// Ctrl-C. Raw mode turns it into a byte instead of a signal, and it
    /// closes the GUI as Ctrl-C does for a window.
    Interrupt,
    /// Pasted text, delivered whole (bracketed paste), so a newline in it
    /// doesn't press Enter.
    Paste(String),
    /// The terminal gained (true) or lost focus.
    Focus(bool),
}

/// The longest escape sequence kept while waiting for its end. Anything
/// longer is garbage and is dropped. A paste has no such limit.
const MAX_SEQUENCE: usize = 4096;

/// Where a bracketed paste ends.
const PASTE_END: &[u8] = b"\x1b[201~";

/// Turns bytes into [`TermEvent`]s across reads.
#[derive(Debug, Default)]
pub struct Parser {
    pending: Vec<u8>,
    /// Inside a bracketed paste: the text so far.
    paste: Option<Vec<u8>>,
    /// The kitty keyboard protocol is on, so a modifier's 8 is Cmd, not
    /// xterm's Meta.
    kitty_keys: bool,
}

/// What one step of parsing found at the start of the pending bytes.
enum Step {
    /// An event and how many bytes it used.
    Event(TermEvent, usize),
    /// A bracketed paste starts after this many bytes.
    PasteStart(usize),
    /// Bytes to drop: a sequence the GUI has no use for.
    Skip(usize),
    /// The bytes so far are the start of something; wait for more.
    Incomplete,
}

impl Parser {
    /// A parser for a terminal with the kitty keyboard protocol on, when
    /// `kitty_keys`, or off.
    pub fn new(kitty_keys: bool) -> Parser {
        Parser {
            kitty_keys,
            ..Parser::default()
        }
    }

    /// Parse `bytes` along with anything left from earlier reads.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<TermEvent> {
        let mut events = Vec::new();
        let mut input = bytes.to_vec();
        loop {
            if let Some(paste) = self.paste.as_mut() {
                paste.append(&mut input);
                let Some(end) = paste
                    .windows(PASTE_END.len())
                    .position(|window| window == PASTE_END)
                else {
                    return events;
                };
                input = paste.split_off(end + PASTE_END.len());
                paste.truncate(end);
                events.push(TermEvent::Paste(
                    String::from_utf8_lossy(paste).into_owned(),
                ));
                self.paste = None;
            }
            self.pending.append(&mut input);
            let mut at = 0;
            while at < self.pending.len() {
                match step(&self.pending[at..], self.kitty_keys) {
                    Step::Event(event, used) => {
                        events.push(event);
                        at += used;
                    }
                    Step::PasteStart(used) => {
                        // The rest is the paste; parse it as such.
                        input = self.pending.split_off(at + used);
                        self.pending.clear();
                        self.paste = Some(Vec::new());
                        break;
                    }
                    Step::Skip(used) => at += used,
                    Step::Incomplete => {
                        if self.pending.len() - at > MAX_SEQUENCE {
                            at = self.pending.len();
                        }
                        break;
                    }
                }
            }
            if self.paste.is_none() {
                self.pending.drain(..at.min(self.pending.len()));
                return events;
            }
        }
    }

    /// Whether unfinished bytes are waiting, so the reader should call
    /// [`Parser::flush`] if nothing more arrives soon. A paste in progress
    /// waits for its end however long that takes.
    pub fn has_pending(&self) -> bool {
        self.paste.is_none() && !self.pending.is_empty()
    }

    /// Give up waiting: a lone `ESC` was the Escape key, and an `ESC` before
    /// a key that never finished is Alt with it. Anything else left over is
    /// dropped.
    pub fn flush(&mut self) -> Vec<TermEvent> {
        if self.paste.is_some() {
            return Vec::new();
        }
        let pending = std::mem::take(&mut self.pending);
        match pending.as_slice() {
            [0x1b] => vec![TermEvent::Key(special("escape", Mods::default()))],
            [0x1b, 0x1b] => vec![
                TermEvent::Key(special("escape", Mods::default())),
                TermEvent::Key(special("escape", Mods::default())),
            ],
            _ => Vec::new(),
        }
    }
}

fn special(name: &str, mods: Mods) -> Key {
    Key {
        name: name.into(),
        text: None,
        mods,
    }
}

fn step(bytes: &[u8], kitty_keys: bool) -> Step {
    let Some(&first) = bytes.first() else {
        return Step::Incomplete;
    };
    match first {
        0x1b => escape(bytes, kitty_keys),
        0x03 => Step::Event(TermEvent::Interrupt, 1),
        _ => match plain(bytes) {
            Some((key, used)) => Step::Event(TermEvent::Key(key), used),
            None if utf8_incomplete(bytes) => Step::Incomplete,
            None => Step::Skip(1),
        },
    }
}

/// A key that isn't an escape sequence: text, or a control byte.
fn plain(bytes: &[u8]) -> Option<(Key, usize)> {
    let first = *bytes.first()?;
    let control = |name: &str| {
        Some((
            Key {
                name: name.into(),
                text: None,
                mods: Mods {
                    ctrl: true,
                    ..Mods::default()
                },
            },
            1,
        ))
    };
    match first {
        b'\r' | b'\n' => Some((special("enter", Mods::default()), 1)),
        b'\t' => Some((special("tab", Mods::default()), 1)),
        0x7f | 0x08 => Some((special("backspace", Mods::default()), 1)),
        0x00 => control("space"),
        0x01..=0x1a => {
            let letter = char::from(b'a' + first - 1).to_string();
            control(&letter)
        }
        0x1c => control("\\"),
        0x1d => control("]"),
        0x1e => control("^"),
        0x1f => control("-"),
        b' ' => Some((
            Key {
                name: "space".into(),
                text: Some(" ".into()),
                mods: Mods::default(),
            },
            1,
        )),
        _ => {
            let len = utf8_len(first)?;
            let text = std::str::from_utf8(bytes.get(..len)?).ok()?;
            let ch = text.chars().next()?;
            Some((text_key(ch), len))
        }
    }
}

/// The key for a typed character. An uppercase letter is its lowercase key
/// with Shift, as GPUI names them; the text keeps the case.
fn text_key(ch: char) -> Key {
    let upper = ch.is_uppercase() && ch.to_lowercase().count() == 1;
    let name = if upper {
        ch.to_lowercase().collect()
    } else {
        ch.to_string()
    };
    Key {
        name,
        text: Some(ch.to_string()),
        mods: Mods {
            shift: upper,
            ..Mods::default()
        },
    }
}

fn utf8_len(first: u8) -> Option<usize> {
    match first {
        0x20..=0x7e => Some(1),
        0xc2..=0xdf => Some(2),
        0xe0..=0xef => Some(3),
        0xf0..=0xf4 => Some(4),
        _ => None,
    }
}

/// The bytes start a UTF-8 character that hasn't fully arrived.
fn utf8_incomplete(bytes: &[u8]) -> bool {
    bytes
        .first()
        .and_then(|first| utf8_len(*first))
        .is_some_and(|len| bytes.len() < len && bytes[1..].iter().all(|b| b & 0xc0 == 0x80))
}

fn escape(bytes: &[u8], kitty_keys: bool) -> Step {
    let Some(&second) = bytes.get(1) else {
        return Step::Incomplete;
    };
    match second {
        b'[' => csi(bytes, kitty_keys),
        b'O' => ss3(bytes),
        // OSC, DCS, APC, PM and SOS: terminal replies, such as a kitty
        // graphics acknowledgement. They end with ST or, for OSC, BEL.
        b']' | b'P' | b'_' | b'^' | b'X' => string_sequence(bytes),
        0x1b => Step::Event(TermEvent::Key(special("escape", Mods::default())), 1),
        _ => match plain(&bytes[1..]) {
            Some((mut key, used)) => {
                key.mods.alt = true;
                key.text = None;
                Step::Event(TermEvent::Key(key), used + 1)
            }
            None if utf8_incomplete(&bytes[1..]) => Step::Incomplete,
            None => Step::Skip(2),
        },
    }
}

fn string_sequence(bytes: &[u8]) -> Step {
    let body = &bytes[2..];
    for (i, byte) in body.iter().enumerate() {
        if *byte == 0x07 {
            return Step::Skip(i + 3);
        }
        if *byte == 0x1b && body.get(i + 1) == Some(&b'\\') {
            return Step::Skip(i + 4);
        }
    }
    Step::Incomplete
}

/// `ESC O x`: arrows and F1–F4 in application cursor mode.
fn ss3(bytes: &[u8]) -> Step {
    let Some(&last) = bytes.get(2) else {
        return Step::Incomplete;
    };
    match final_key(last, Mods::default()) {
        Some(key) => Step::Event(TermEvent::Key(key), 3),
        None => Step::Skip(3),
    }
}

/// The key a CSI or SS3 sequence's final byte names.
fn final_key(last: u8, mods: Mods) -> Option<Key> {
    let name = match last {
        b'A' => "up",
        b'B' => "down",
        b'C' => "right",
        b'D' => "left",
        b'H' => "home",
        b'F' => "end",
        b'P' => "f1",
        b'Q' => "f2",
        b'R' => "f3",
        b'S' => "f4",
        _ => return None,
    };
    Some(special(name, mods))
}

fn csi(bytes: &[u8], kitty_keys: bool) -> Step {
    // Parameters and intermediates, then one final byte in 0x40..=0x7e.
    let body = &bytes[2..];
    let Some(end) = body.iter().position(|b| (0x40..=0x7e).contains(b)) else {
        return if body.iter().all(|b| (0x20..=0x3f).contains(b)) {
            Step::Incomplete
        } else {
            Step::Skip(2)
        };
    };
    let used = end + 3;
    let params = &body[..end];
    let last = body[end];
    if params.first() == Some(&b'<') && (last == b'M' || last == b'm') {
        return match sgr_mouse(&params[1..], last == b'm') {
            Some(mouse) => Step::Event(TermEvent::Mouse(mouse), used),
            None => Step::Skip(used),
        };
    }
    // A parameter's sub-parameters follow a `:`, such as the kitty keyboard
    // protocol's shifted key; only the first counts.
    let numbers: Vec<u32> = std::str::from_utf8(params)
        .unwrap_or("")
        .split(';')
        .map(|p| p.split(':').next().unwrap_or("").parse().unwrap_or(0))
        .collect();
    let mods = numbers
        .get(1)
        .map(|m| key_mods(*m, kitty_keys))
        .unwrap_or_default();
    if params.is_empty() && (last == b'I' || last == b'O') {
        return Step::Event(TermEvent::Focus(last == b'I'), used);
    }
    if params == b"200" && last == b'~' {
        return Step::PasteStart(used);
    }
    let key = match last {
        b'Z' => Some(special(
            "tab",
            Mods {
                shift: true,
                ..Mods::default()
            },
        )),
        b'~' => tilde_key(numbers.first().copied().unwrap_or(0), mods),
        b'u' => {
            let code = numbers.first().copied().unwrap_or(0);
            // Ctrl-C closes the GUI, as the byte it is without the protocol does.
            let ctrl_only = Mods {
                ctrl: true,
                ..Mods::default()
            };
            if code == u32::from(b'c') && mods == ctrl_only {
                return Step::Event(TermEvent::Interrupt, used);
            }
            kitty_key(code, mods)
        }
        _ => final_key(last, mods),
    };
    match key {
        Some(key) => Step::Event(TermEvent::Key(key), used),
        None => Step::Skip(used),
    }
}

/// A key's modifier parameter: 1 plus Shift 1, Alt 2, Ctrl 4, and 8, which
/// is xterm's Meta, read as Alt, or Cmd under the kitty keyboard protocol.
/// The protocol's Hyper, Meta, Caps Lock and Num Lock are left out.
fn key_mods(param: u32, kitty_keys: bool) -> Mods {
    let bits = param.saturating_sub(1);
    let eight = bits & 8 != 0;
    Mods {
        shift: bits & 1 != 0,
        alt: bits & 2 != 0 || (eight && !kitty_keys),
        ctrl: bits & 4 != 0,
        platform: eight && kitty_keys,
    }
}

/// The key a kitty keyboard protocol `CSI code ; mods u` names. `code` is
/// the key's Unicode code point, lowercase for letters, or a number the
/// protocol gives keys that type no text, such as the keypad's.
fn kitty_key(code: u32, mods: Mods) -> Option<Key> {
    let name = match code {
        27 => "escape",
        13 | 57414 => "enter",
        9 => "tab",
        8 | 127 => "backspace",
        32 => "space",
        57417 => "left",
        57418 => "right",
        57419 => "up",
        57420 => "down",
        57421 => "pageup",
        57422 => "pagedown",
        57423 => "home",
        57424 => "end",
        57425 => "insert",
        57426 => "delete",
        _ => {
            let ch = match code {
                57399..=57408 => char::from_digit(code - 57399, 10),
                57409 => Some('.'),
                57410 => Some('/'),
                57411 => Some('*'),
                57412 => Some('-'),
                57413 => Some('+'),
                57415 => Some('='),
                // The protocol numbers other keys, such as F13 and the
                // modifier keys, in the private use area.
                _ => char::from_u32(code)
                    .filter(|ch| !ch.is_control() && !('\u{e000}'..='\u{f8ff}').contains(ch)),
            }?;
            // Terminals send a key with at most Shift held as text, but
            // `kitty @ send-key` sends it this way. Only a letter's shifted
            // text is known without the protocol's alternate keys.
            let types = !(mods.ctrl || mods.alt || mods.platform);
            let text = (types && (!mods.shift || ch.is_alphabetic())).then(|| {
                if mods.shift {
                    ch.to_uppercase().collect()
                } else {
                    ch.to_string()
                }
            });
            return Some(Key {
                name: ch.to_string(),
                text,
                mods,
            });
        }
    };
    Some(special(name, mods))
}

fn tilde_key(code: u32, mods: Mods) -> Option<Key> {
    let name = match code {
        1 | 7 => "home",
        2 => "insert",
        3 => "delete",
        4 | 8 => "end",
        5 => "pageup",
        6 => "pagedown",
        11 => "f1",
        12 => "f2",
        13 => "f3",
        14 => "f4",
        15 => "f5",
        17 => "f6",
        18 => "f7",
        19 => "f8",
        20 => "f9",
        21 => "f10",
        23 => "f11",
        24 => "f12",
        _ => return None,
    };
    Some(special(name, mods))
}

fn sgr_mouse(params: &[u8], release: bool) -> Option<Mouse> {
    let text = std::str::from_utf8(params).ok()?;
    let mut parts = text.split(';').map(|p| p.parse::<u32>().ok());
    let (code, x, y) = (parts.next()??, parts.next()??, parts.next()??);
    let mods = Mods {
        shift: code & 4 != 0,
        alt: code & 8 != 0,
        ctrl: code & 16 != 0,
        platform: false,
    };
    let button = match code & 3 {
        0 => Some(Button::Left),
        1 => Some(Button::Middle),
        2 => Some(Button::Right),
        _ => None,
    };
    let kind = if code & 64 != 0 {
        match code & 3 {
            0 => MouseKind::Scroll { dx: 0, dy: -1 },
            1 => MouseKind::Scroll { dx: 0, dy: 1 },
            2 => MouseKind::Scroll { dx: -1, dy: 0 },
            _ => MouseKind::Scroll { dx: 1, dy: 0 },
        }
    } else if code & 128 != 0 {
        // Back, forward and other extra buttons.
        return None;
    } else if code & 32 != 0 {
        MouseKind::Move(button)
    } else if release {
        // SGR names the released button; the older encoding said 3.
        MouseKind::Release(button.unwrap_or(Button::Left))
    } else {
        MouseKind::Press(button?)
    };
    Some(Mouse {
        kind,
        x: x.saturating_sub(1),
        y: y.saturating_sub(1),
        mods,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, text: Option<&str>, mods: Mods) -> TermEvent {
        TermEvent::Key(Key {
            name: name.into(),
            text: text.map(Into::into),
            mods,
        })
    }

    fn ctrl() -> Mods {
        Mods {
            ctrl: true,
            ..Mods::default()
        }
    }

    #[test]
    fn text_and_control_keys() {
        let mut p = Parser::default();
        let events = p.feed(b"aB \r\x7f\t\x01\x03");
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        assert_eq!(
            events,
            vec![
                key("a", Some("a"), Mods::default()),
                key("b", Some("B"), shift),
                key("space", Some(" "), Mods::default()),
                key("enter", None, Mods::default()),
                key("backspace", None, Mods::default()),
                key("tab", None, Mods::default()),
                key("a", None, ctrl()),
                TermEvent::Interrupt,
            ]
        );
    }

    #[test]
    fn utf8_split_across_reads() {
        let mut p = Parser::default();
        let bytes = "é".as_bytes();
        assert!(p.feed(&bytes[..1]).is_empty());
        assert!(p.has_pending());
        assert_eq!(
            p.feed(&bytes[1..]),
            vec![key("é", Some("é"), Mods::default())]
        );
        assert!(!p.has_pending());
    }

    #[test]
    fn arrows_and_modified_keys() {
        let mut p = Parser::default();
        let events = p.feed(b"\x1b[A\x1bOB\x1b[1;5C\x1b[3~\x1b[5;2~\x1b[Z\x1b[15~");
        assert_eq!(
            events,
            vec![
                key("up", None, Mods::default()),
                key("down", None, Mods::default()),
                key("right", None, ctrl()),
                key("delete", None, Mods::default()),
                key(
                    "pageup",
                    None,
                    Mods {
                        shift: true,
                        ..Mods::default()
                    }
                ),
                key(
                    "tab",
                    None,
                    Mods {
                        shift: true,
                        ..Mods::default()
                    }
                ),
                key("f5", None, Mods::default()),
            ]
        );
    }

    #[test]
    fn sequence_split_across_reads() {
        let mut p = Parser::default();
        assert!(p.feed(b"\x1b[1;").is_empty());
        assert_eq!(p.feed(b"5A"), vec![key("up", None, ctrl())]);
    }

    #[test]
    fn lone_escape_waits_then_flushes() {
        let mut p = Parser::default();
        assert!(p.feed(b"\x1b").is_empty());
        assert!(p.has_pending());
        assert_eq!(p.flush(), vec![key("escape", None, Mods::default())]);
        assert!(!p.has_pending());
    }

    #[test]
    fn alt_key() {
        let mut p = Parser::default();
        assert_eq!(
            p.feed(b"\x1bx"),
            vec![key(
                "x",
                None,
                Mods {
                    alt: true,
                    ..Mods::default()
                }
            )]
        );
    }

    #[test]
    fn replies_and_unknown_sequences_are_dropped() {
        let mut p = Parser::default();
        let events = p.feed(b"\x1b_Gi=1;OK\x1b\\\x1b]11;rgb:0/0/0\x07\x1b[?62;4c\x1b[?1016;2$yx");
        assert_eq!(events, vec![key("x", Some("x"), Mods::default())]);
        // An unfinished reply waits instead of typing its text.
        assert!(p.feed(b"\x1b_Gi=1;O").is_empty());
        assert_eq!(
            p.feed(b"K\x1b\\y"),
            vec![key("y", Some("y"), Mods::default())]
        );
    }

    #[test]
    fn sgr_mouse_events() {
        let mut p = Parser::default();
        let events = p.feed(
            b"\x1b[<0;10;5M\x1b[<0;10;5m\x1b[<32;11;5M\x1b[<35;12;6M\x1b[<65;1;1M\x1b[<18;2;3M",
        );
        let at = |kind, x, y, mods| TermEvent::Mouse(Mouse { kind, x, y, mods });
        assert_eq!(
            events,
            vec![
                at(MouseKind::Press(Button::Left), 9, 4, Mods::default()),
                at(MouseKind::Release(Button::Left), 9, 4, Mods::default()),
                at(MouseKind::Move(Some(Button::Left)), 10, 4, Mods::default()),
                at(MouseKind::Move(None), 11, 5, Mods::default()),
                at(MouseKind::Scroll { dx: 0, dy: 1 }, 0, 0, Mods::default()),
                at(MouseKind::Press(Button::Right), 1, 2, ctrl()),
            ]
        );
    }

    #[test]
    fn focus_reports() {
        let mut p = Parser::default();
        assert_eq!(
            p.feed(b"\x1b[O\x1b[I"),
            vec![TermEvent::Focus(false), TermEvent::Focus(true)]
        );
    }

    #[test]
    fn paste_arrives_whole_across_reads() {
        let mut p = Parser::default();
        assert!(p.feed(b"a\x1b[200~one\r").len() == 1);
        assert!(!p.has_pending(), "a paste waits without a flush");
        assert!(p.flush().is_empty());
        let long = "x".repeat(MAX_SEQUENCE * 2);
        assert!(p.feed(long.as_bytes()).is_empty());
        let events = p.feed(b"two\x1b[201");
        assert!(events.is_empty());
        assert_eq!(
            p.feed(b"~b"),
            vec![
                TermEvent::Paste(format!("one\r{long}two")),
                key("b", Some("b"), Mods::default()),
            ]
        );
    }

    #[test]
    fn kitty_keys_carry_cmd_and_escape() {
        let mut p = Parser::new(true);
        let cmd = Mods {
            platform: true,
            ..Mods::default()
        };
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        let events = p.feed(
            b"\x1b[115;9u\x1b[27u\x1b[97;3u\x1b[13;2u\x1b[1;9A\x1b[105;5u\x1b[97:65;6u\x1b[57419u\x1b[57376u\x1b[99;5u",
        );
        assert_eq!(
            events,
            vec![
                key("s", None, cmd),
                key("escape", None, Mods::default()),
                key("a", None, alt),
                key("enter", None, shift),
                key("up", None, cmd),
                key("i", None, ctrl()),
                key(
                    "a",
                    None,
                    Mods {
                        shift: true,
                        ctrl: true,
                        ..Mods::default()
                    }
                ),
                key("up", None, Mods::default()),
                TermEvent::Interrupt,
            ]
        );
        assert!(!p.has_pending(), "escape needs no wait");
        assert_eq!(
            p.feed(b"\x1b[113;2u\x1b[49u\x1b[49;2u"),
            vec![
                key("q", Some("Q"), shift),
                key("1", Some("1"), Mods::default()),
                key("1", None, shift),
            ]
        );
    }

    #[test]
    fn without_kitty_keys_eight_is_meta() {
        let mut p = Parser::default();
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        assert_eq!(p.feed(b"\x1b[1;9A"), vec![key("up", None, alt)]);
    }

    #[test]
    fn garbage_is_bounded() {
        let mut p = Parser::default();
        let mut junk = b"\x1b]".to_vec();
        junk.extend(std::iter::repeat_n(b'x', MAX_SEQUENCE + 10));
        assert!(p.feed(&junk).is_empty());
        assert!(!p.has_pending());
    }
}
