//! Styled text without GPUI types: a string and runs of it drawn in a
//! style. Three things paint text: ANSI escapes in text from closures
//! ([`super::ansi`]), syntax highlighting of previewed files
//! ([`super::syntax`]), and `LS_COLORS` for file names
//! ([`super::ls_colors`]). They share `lscolors`' style type, which holds
//! the terminal's 16 colors, the 256-color palette and 24-bit colors, so the
//! view turns all of them into GPUI styles in one place.

use std::ops::Range;

pub use lscolors::{Color, Style};

/// Byte ranges into a [`Painted`] text and their styles, in order and not
/// overlapping. Text outside every range is drawn plain.
pub type Spans = Vec<(Range<usize>, Style)>;

/// Text with the styles to draw it in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Painted {
    pub text: String,
    pub spans: Spans,
}

/// Add a run to `spans`, joined to the previous run when it continues it in
/// the same style. Empty runs and plain ones are left out.
pub fn push_span(spans: &mut Spans, range: Range<usize>, style: Style) {
    if range.is_empty() || style == Style::default() {
        return;
    }
    match spans.last_mut() {
        Some((last, prev)) if *prev == style && last.end == range.start => last.end = range.end,
        _ => spans.push((range, style)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbors_in_one_style_join() {
        let red = Style {
            foreground: Some(Color::Red),
            ..Style::default()
        };
        let mut spans = Spans::new();
        push_span(&mut spans, 0..2, red);
        push_span(&mut spans, 2..4, red);
        push_span(&mut spans, 4..4, red);
        push_span(&mut spans, 4..6, Style::default());
        push_span(&mut spans, 6..7, red);
        assert_eq!(spans, vec![(0..4, red), (6..7, red)]);
    }
}
