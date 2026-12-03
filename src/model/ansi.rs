//! Text with ANSI escapes, as `nu-highlight`, `ansi` and `bat --color=always`
//! write it, turned into [`Painted`] text. SGR sequences (`ESC [ ... m`)
//! become styles. Every other escape, such as OSC 8 hyperlinks and cursor
//! moves, is dropped and only its visible text is kept. `vte`, the escape
//! parser terminals use, splits the input, so an escape is never cut in the
//! middle.

use vte::{Params, ParamsIter, Parser, Perform};

use super::paint::{Color, Painted, Spans, Style, push_span};

/// `text` with its escapes turned into styles.
///
/// # Arguments
///
/// * `text` - text from a closure or the shell, which may hold escapes
///
/// # Returns
///
/// The visible text and its styled runs, or `None` when `text` has no
/// escapes and draws as it is.
///
/// # Examples
///
/// ```ignore
/// let painted = parse("\x1b[1;32mok\x1b[0m done").expect("has escapes");
/// assert_eq!(painted.text(), "ok done");
/// assert_eq!(painted.spans()[0].0, 0..2);
/// ```
pub fn parse(text: &str) -> Option<Painted> {
    if !text.contains('\x1b') {
        return None;
    }
    let mut painter = Painter {
        text: String::with_capacity(text.len()),
        spans: Spans::new(),
        style: Style::default(),
        run_start: 0,
    };
    // `Parser` is generic over the most OSC bytes it buffers; the default
    // is plenty, since OSC text is dropped.
    let mut parser: Parser = Parser::new();
    parser.advance(&mut painter, text.as_bytes());
    painter.end_run();
    Some(Painted::new(painter.text, painter.spans))
}

/// `text` as it shows, without its escapes, for searching and sorting what
/// a table cell draws in color.
///
/// # Returns
///
/// The visible text; `text` itself when it has no escapes.
pub fn strip(text: String) -> String {
    match parse(&text) {
        Some(painted) => painted.into_parts().0,
        None => text,
    }
}

/// Collects the visible text and closes a style run at each SGR sequence.
struct Painter {
    text: String,
    spans: Spans,
    style: Style,
    /// Where the run in `style` started in `text`.
    run_start: usize,
}

impl Painter {
    fn end_run(&mut self) {
        push_span(&mut self.spans, self.run_start..self.text.len(), self.style);
        self.run_start = self.text.len();
    }
}

impl Perform for Painter {
    fn print(&mut self, c: char) {
        self.text.push(c);
    }

    /// Control bytes: newlines and tabs are text; the rest (`\r`, bells,
    /// backspaces) only move a terminal's cursor.
    fn execute(&mut self, byte: u8) {
        if matches!(byte, b'\n' | b'\t') {
            self.text.push(char::from(byte));
        }
    }

    /// Only plain SGR sequences style text. `vte` puts a private marker
    /// (`ESC [ > 4 ; 2 m`, xterm's modifyOtherKeys) in `intermediates`, and
    /// sets `ignore` when a sequence has more parameters than it keeps;
    /// terminals don't read either as colors.
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if action != 'm' || ignore || !intermediates.is_empty() {
            return;
        }
        self.end_run();
        apply_sgr(&mut self.style, params);
    }
}

/// Apply one SGR sequence to `style`. `ESC [ m` with no parameters resets,
/// as `ESC [ 0 m` does.
fn apply_sgr(style: &mut Style, params: &Params) {
    if params.is_empty() {
        *style = Style::default();
        return;
    }
    let mut params = params.iter();
    // Each item is one parameter with its colon-separated subparameters, so
    // `38;5;81` is three items and `38:5:81` is one.
    while let Some(param) = params.next() {
        let font = &mut style.font_style;
        match param {
            [0] => *style = Style::default(),
            [1] => font.bold = true,
            [2] => font.dimmed = true,
            [3] => font.italic = true,
            // `4:0` turns underline off; `4:1` to `4:5` pick a line shape.
            [4] => font.underline = true,
            [4, shape, ..] => font.underline = *shape != 0,
            [5] => font.slow_blink = true,
            [6] => font.rapid_blink = true,
            [7] => font.reverse = true,
            [8] => font.hidden = true,
            [9] => font.strikethrough = true,
            [22] => {
                font.bold = false;
                font.dimmed = false;
            }
            [23] => font.italic = false,
            [24] => font.underline = false,
            [25] => {
                font.slow_blink = false;
                font.rapid_blink = false;
            }
            [27] => font.reverse = false,
            [28] => font.hidden = false,
            [29] => font.strikethrough = false,
            [n @ 30..=37] => style.foreground = Some(named(n - 30)),
            [38, rest @ ..] => style.foreground = extended(rest, &mut params),
            [39] => style.foreground = None,
            [n @ 40..=47] => style.background = Some(named(n - 40)),
            [48, rest @ ..] => style.background = extended(rest, &mut params),
            [49] => style.background = None,
            [58, rest @ ..] => style.underline = extended(rest, &mut params),
            [59] => style.underline = None,
            [n @ 90..=97] => style.foreground = Some(named(n - 90 + 8)),
            [n @ 100..=107] => style.background = Some(named(n - 100 + 8)),
            _ => {}
        }
    }
}

/// The color after a 38, 48 or 58: `5;n` from the 256-color palette or
/// `2;r;g;b`. `sub` holds what came after the 38 in its own parameter
/// (`38:5:81`); when it is empty the color is in the next parameters
/// (`38;5;81`), which this takes from `rest`.
fn extended(sub: &[u16], rest: &mut ParamsIter<'_>) -> Option<Color> {
    // Parameters past 255 are out of range for a color; they clamp.
    let byte = |n: u16| u8::try_from(n).unwrap_or(u8::MAX);
    match sub {
        [5, n] => Some(Color::Fixed(byte(*n))),
        // ITU T.416 puts a color space id before the components.
        [2, r, g, b] | [2, _, r, g, b] => Some(Color::RGB(byte(*r), byte(*g), byte(*b))),
        [] => {
            let mut next = || rest.next().and_then(|p| p.first()).map(|n| byte(*n));
            match next() {
                Some(5) => next().map(Color::Fixed),
                Some(2) => Some(Color::RGB(next()?, next()?, next()?)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// One of the terminal's 16 colors by palette index.
fn named(index: u16) -> Color {
    match index {
        0 => Color::Black,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        7 => Color::White,
        8 => Color::BrightBlack,
        9 => Color::BrightRed,
        10 => Color::BrightGreen,
        11 => Color::BrightYellow,
        12 => Color::BrightBlue,
        13 => Color::BrightMagenta,
        14 => Color::BrightCyan,
        _ => Color::BrightWhite,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lscolors::FontStyle;

    fn fg(color: Color) -> Style {
        Style {
            foreground: Some(color),
            ..Style::default()
        }
    }

    #[test]
    fn plain_text_needs_no_painting() {
        assert_eq!(parse("just text\n"), None);
    }

    #[test]
    fn sgr_colors_become_styles_and_escapes_go() {
        let painted = parse("\x1b[1;32mok\x1b[0m and \x1b[31mbad\x1b[m.").expect("escapes");
        assert_eq!(painted.text(), "ok and bad.");
        let bold_green = Style {
            foreground: Some(Color::Green),
            font_style: FontStyle {
                bold: true,
                ..FontStyle::default()
            },
            ..Style::default()
        };
        assert_eq!(
            painted.spans(),
            &vec![(0..2, bold_green), (7..10, fg(Color::Red))]
        );
    }

    #[test]
    fn palette_and_rgb_colors_in_both_forms() {
        let painted = parse(concat!(
            "\x1b[38;5;81ma\x1b[38:5:82mb",
            "\x1b[38;2;1;2;3mc\x1b[38:2::4:5:6md",
            "\x1b[48;5;186;38;5;16me\x1b[0m"
        ))
        .expect("escapes");
        assert_eq!(painted.text(), "abcde");
        assert_eq!(
            painted.spans(),
            &vec![
                (0..1, fg(Color::Fixed(81))),
                (1..2, fg(Color::Fixed(82))),
                (2..3, fg(Color::RGB(1, 2, 3))),
                (3..4, fg(Color::RGB(4, 5, 6))),
                (
                    4..5,
                    Style {
                        foreground: Some(Color::Fixed(16)),
                        background: Some(Color::Fixed(186)),
                        ..Style::default()
                    }
                ),
            ]
        );
    }

    #[test]
    fn resets_undo_one_attribute_each() {
        let painted = parse("\x1b[1;3;4;91mx\x1b[22;23;24my\x1b[39mz").expect("escapes");
        assert_eq!(painted.text(), "xyz");
        assert_eq!(painted.spans()[1], (1..2, fg(Color::BrightRed)));
        assert_eq!(painted.spans().len(), 2, "z is plain");
    }

    #[test]
    fn hyperlinks_keep_their_text_only() {
        // `ls` writes OSC 8 links when `clickable_links` is on.
        let painted = parse("\x1b]8;;file:///tmp/a.rs\x1b\\\x1b[36ma.rs\x1b[0m\x1b]8;;\x1b\\ end")
            .expect("escapes");
        assert_eq!(painted.text(), "a.rs end");
        assert_eq!(painted.spans(), &vec![(0..4, fg(Color::Cyan))]);
    }

    #[test]
    fn ranges_count_bytes_of_wide_characters() {
        let painted = parse("é\x1b[35m日本\x1b[0m\r\n\tz").expect("escapes");
        assert_eq!(painted.text(), "é日本\n\tz");
        let (range, _) = &painted.spans()[0];
        assert_eq!(&painted.text()[range.clone()], "日本");
    }

    #[test]
    fn private_sequences_ending_in_m_are_not_colors() {
        let painted = parse("\x1b[>4;2ma\x1b[?1mb\x1b[31mc").expect("escapes");
        assert_eq!(painted.text(), "abc");
        assert_eq!(painted.spans(), &vec![(2..3, fg(Color::Red))]);
    }

    #[test]
    fn stripping_keeps_the_visible_text() {
        assert_eq!(strip("\x1b[96mcall\x1b[0m decl 3".into()), "call decl 3");
        assert_eq!(strip("plain\r\n".into()), "plain\r\n", "untouched");
    }

    #[test]
    fn cursor_moves_are_dropped() {
        let painted = parse("a\x1b[2Kb\x1b[1Ac").expect("escapes");
        assert_eq!(painted.text(), "abc");
        assert!(painted.spans().is_empty());
    }
}
