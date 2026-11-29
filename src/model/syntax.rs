//! Syntax highlighting for `gui preview`'s file text, as fffinder does it:
//! bat's grammars for syntect (Rust, Python, JavaScript, C, Go, shell,
//! TOML, YAML, CSV and nearly two hundred more) and a light or dark theme to
//! match the window. Loading the grammars takes a while the first time, so
//! the view calls this off the UI thread.

use std::path::Path;
use std::sync::OnceLock;

use syntect::easy::HighlightLines;
use syntect::highlighting::{self, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

use super::paint::{Color, Spans, Style, push_span};

/// Lines longer than this (minified files) aren't highlighted: the
/// grammars get slow on them, and the colors don't help.
const LONGEST_LINE: usize = 2_000;

/// syntect's themes for each window theme. Their foregrounds suit the
/// window's own background closely enough that the theme backgrounds are
/// left out.
const DARK_THEME: &str = "base16-ocean.dark";
const LIGHT_THEME: &str = "InspiredGitHub";

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

fn themes() -> &'static ThemeSet {
    static SET: OnceLock<ThemeSet> = OnceLock::new();
    SET.get_or_init(ThemeSet::load_defaults)
}

/// The grammar for the file at `path` whose text starts with `first_line`:
/// by extension, then by whole name (`Makefile`, `Dockerfile`), then by a
/// `#!` line. `None` for plain text.
fn grammar(path: &Path, first_line: &str) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    let by_name = |name: &str| set.find_syntax_by_extension(name);
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        // JSON Lines is JSON, line by line.
        .and_then(|ext| match ext.as_str() {
            "jsonl" | "ndjson" => by_name("json"),
            other => by_name(other),
        })
        .or_else(|| path.file_name().and_then(|n| by_name(&n.to_string_lossy())))
        .or_else(|| set.find_syntax_by_first_line(first_line))
        .filter(|s| s.name != "Plain Text")
}

fn to_style(style: highlighting::Style) -> Style {
    let c = style.foreground;
    let font = style.font_style;
    let mut out = Style {
        foreground: Some(Color::RGB(c.r, c.g, c.b)),
        ..Style::default()
    };
    out.font_style.bold = font.contains(highlighting::FontStyle::BOLD);
    out.font_style.italic = font.contains(highlighting::FontStyle::ITALIC);
    out.font_style.underline = font.contains(highlighting::FontStyle::UNDERLINE);
    out
}

/// Colored runs covering `text`, the start of the file at `path`.
///
/// # Arguments
///
/// * `text` - the start of the file, as the preview shows it
/// * `path` - the file, whose name picks the grammar
/// * `dark` - whether the window is dark, which picks the colors
///
/// # Returns
///
/// The runs, or `None` when no grammar knows the file, or a line is too
/// long to be worth it.
///
/// # Examples
///
/// ```ignore
/// let spans = highlight("fn main() {}\n", Path::new("main.rs"), true).expect("Rust");
/// assert_eq!(spans.last().map(|s| s.0.end), Some(13));
/// ```
pub fn highlight(text: &str, path: &Path, dark: bool) -> Option<Spans> {
    if text.lines().any(|line| line.len() > LONGEST_LINE) {
        return None;
    }
    let syntax = grammar(path, text.lines().next().unwrap_or_default())?;
    let theme = &themes().themes[if dark { DARK_THEME } else { LIGHT_THEME }];
    let mut lines = HighlightLines::new(syntax, theme);
    let mut spans = Spans::new();
    let mut at = 0;
    for line in LinesWithEndings::from(text) {
        for (style, piece) in lines.highlight_line(line, syntaxes()).ok()? {
            push_span(&mut spans, at..at + piece.len(), to_style(style));
            at += piece.len();
        }
    }
    Some(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_languages_are_colored_end_to_end() {
        let text = "fn main() {\n    let x = 1; // one\n}\n";
        let spans = highlight(text, Path::new("main.rs"), false).expect("Rust is known");
        assert_eq!(spans.first().map(|s| s.0.start), Some(0));
        assert_eq!(spans.last().map(|s| s.0.end), Some(text.len()));
        assert!(spans.len() > 3, "more than one color");
        assert!(
            spans.windows(2).all(|w| w[0].0.end <= w[1].0.start),
            "runs are in order and don't overlap"
        );
    }

    #[test]
    fn grammars_come_from_extension_name_or_first_line() {
        assert!(highlight("#!/bin/sh\necho hi\n", Path::new("run"), true).is_some());
        assert!(highlight("[a]\nb = 1\n", Path::new("Cargo.toml"), true).is_some());
        assert!(highlight("{\"a\": 1}\n", Path::new("rows.jsonl"), true).is_some());
        assert!(highlight("all:\n\techo\n", Path::new("Makefile"), true).is_some());
        assert!(highlight("# Title\n", Path::new("README.MD"), true).is_some());
        assert!(highlight("just words", Path::new("notes.txt"), false).is_none());
    }

    #[test]
    fn minified_lines_are_left_plain() {
        let minified = format!("var a={};\n", "1,".repeat(3_000));
        assert!(highlight(&minified, Path::new("app.js"), false).is_none());
    }

    #[test]
    fn dark_and_light_windows_get_different_colors() {
        let text = "let x = \"s\";\n";
        let dark = highlight(text, Path::new("a.js"), true);
        let light = highlight(text, Path::new("a.js"), false);
        assert_ne!(dark, light);
    }
}
