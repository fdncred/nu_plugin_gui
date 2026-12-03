//! Markdown text from the rows `from md` makes, so `open README.md | gui
//! markdown` shows the file as Markdown, not a table of its parts.
//!
//! Each row is one piece of the document, `{element, content,
//! content_span, attributes?}`, where `content_span` gives the lines and
//! columns the piece came from. With the file at hand, the lines the rows
//! cover are read back from it ([`source_lines`]): the document as written,
//! or the part of it that rows a `where` kept. Without it the text is put
//! back together from the rows ([`rebuild`]), which keeps headings, lists,
//! code, links, images, rules and tables, but not emphasis or block quotes:
//! `from md` keeps no trace of those.

use std::ops::RangeInclusive;

use nu_protocol::{Record, Value};

/// One row of `from md`.
struct Piece<'a> {
    element: &'a str,
    content: &'a str,
    /// First and last line, counted from 1.
    lines: Option<RangeInclusive<usize>>,
    /// The columns the piece starts and ends at on its lines.
    columns: Option<(usize, usize)>,
    attributes: Option<&'a Record>,
}

impl<'a> Piece<'a> {
    fn new(row: &'a Value) -> Option<Self> {
        let record = row.as_record().ok()?;
        let element = record.get("element")?.as_str().ok()?;
        let content = record.get("content")?.as_str().ok()?;
        let point = |edge: &str| {
            let at = record.get("content_span")?.as_record().ok()?.get(edge)?;
            let at = at.as_record().ok()?;
            let number = |key: &str| usize::try_from(at.get(key)?.as_int().ok()?).ok();
            Some((number("line")?, number("column")?))
        };
        let (start, end) = (point("start"), point("end"));
        Some(Self {
            element,
            content,
            lines: start.zip(end).map(|(s, e)| s.0..=e.0.max(s.0)),
            columns: start.zip(end).map(|(s, e)| (s.1, e.1)),
            attributes: record.get("attributes").and_then(|a| a.as_record().ok()),
        })
    }

    fn attribute(&self, key: &str) -> Option<&'a Value> {
        self.attributes?.get(key)
    }

    fn text(&self, key: &str) -> Option<&'a str> {
        self.attribute(key)?.as_str().ok()
    }

    fn first_line(&self) -> Option<usize> {
        self.lines.as_ref().map(|l| *l.start())
    }

    fn last_line(&self) -> Option<usize> {
        self.lines.as_ref().map(|l| *l.end())
    }

    /// What starts the piece's line: `## ` for a heading, `  - ` for a
    /// nested item, `1. [x] ` for a ticked one in a numbered list.
    fn line_start(&self) -> String {
        if let Some(depth) = self.attribute("depth").and_then(|d| d.as_int().ok()) {
            let depth = usize::try_from(depth).unwrap_or(1).clamp(1, 6);
            return format!("{} ", "#".repeat(depth));
        }
        let Some(ordered) = self.attribute("ordered").and_then(|o| o.as_bool().ok()) else {
            return String::new();
        };
        let level = self
            .attribute("level")
            .and_then(|l| l.as_int().ok())
            .and_then(|l| usize::try_from(l).ok())
            .unwrap_or(0);
        let task = match self.attribute("checked").and_then(|c| c.as_bool().ok()) {
            Some(true) => "[x] ",
            Some(false) => "[ ] ",
            None => "",
        };
        let marker = if ordered { "1." } else { "-" };
        format!("{}{marker} {task}", "  ".repeat(level))
    }

    /// The piece as Markdown.
    fn markdown(&self) -> String {
        let url = self.text("url");
        match self.element.to_ascii_lowercase().as_str() {
            "code" => format!(
                "```{}\n{}\n```",
                self.text("lang").unwrap_or_default(),
                self.content
            ),
            "code_inline" => format!("`{}`", self.content),
            "image" => format!(
                "![{}]({})",
                self.text("alt").unwrap_or_default(),
                url.unwrap_or_default()
            ),
            "horizontal_rule" => "---".into(),
            "math" => format!("$$\n{}\n$$", self.content),
            "table_align" => {
                let cells: Vec<&str> = self.text("align").unwrap_or("---").split(',').collect();
                format!("|{}|", cells.join("|"))
            }
            _ => match url {
                Some(url) => format!("[{}]({url})", self.content),
                None => self.content.to_string(),
            },
        }
    }
}

/// Whether `value` is what `from md` makes: a list of `{element, content}`
/// records.
pub fn is_rows(value: &Value) -> bool {
    match value {
        Value::List { vals, .. } => {
            !vals.is_empty()
                && vals.iter().all(|row| {
                    row.as_record()
                        .is_ok_and(|r| r.contains("element") && r.contains("content"))
                })
        }
        _ => false,
    }
}

/// The lines of `source` that `rows` came from, in order, with one blank
/// line where rows skip lines.
///
/// # Arguments
///
/// * `rows` - `from md` rows of `source`
/// * `source` - the Markdown file's text
///
/// # Returns
///
/// `None` when a row has no place in `source`, or its content isn't in its
/// lines there (the file changed, or the rows were edited), so the caller
/// can [`rebuild`] instead.
pub fn source_lines(rows: &[Value], source: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut ranges: Vec<RangeInclusive<usize>> = rows
        .iter()
        .map(|row| {
            let piece = Piece::new(row)?;
            let range = piece.lines?;
            let (first, last) = (*range.start(), (*range.end()).min(lines.len()));
            let written = lines.get(first.checked_sub(1)?..last)?.join("\n");
            contains_ignoring_space(&written, piece.content).then_some(range)
        })
        .collect::<Option<_>>()?;
    ranges.sort_by_key(|r| *r.start());
    let mut out: Vec<&str> = Vec::new();
    let mut shown = 0;
    for range in ranges {
        let (first, last) = (*range.start(), (*range.end()).min(lines.len()));
        if first == 0 || first > lines.len() {
            return None;
        }
        if shown > 0 && first > shown + 1 {
            out.push("");
        }
        let from = first.max(shown + 1);
        if from <= last {
            out.extend(&lines[from - 1..last]);
            shown = last;
        }
    }
    Some(out.join("\n"))
}

/// Whether `text` holds `part`, whatever whitespace each has: `from md`
/// joins wrapped lines without their indent.
fn contains_ignoring_space(text: &str, part: &str) -> bool {
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    squeeze(text).contains(&squeeze(part))
}

/// Markdown put back together from `from md` rows (see the module docs for
/// what is lost).
pub fn rebuild(rows: &[Value]) -> String {
    let pieces: Vec<Piece> = rows.iter().filter_map(Piece::new).collect();
    let table_lines = table_lines(&pieces);
    let mut out: Vec<String> = Vec::new();
    let mut line: Option<usize> = None;
    let mut last_line = 0;
    let mut last_column = 0;
    for piece in &pieces {
        let same_line = line.is_some() && piece.first_line() == line;
        let in_table = piece.first_line().is_some_and(|l| table_lines.contains(&l));
        if same_line && let Some(current) = out.last_mut() {
            // Cells are a `|` apart; inline markup sits closer.
            if in_table
                && piece
                    .columns
                    .is_some_and(|(start, _)| start >= last_column + 2)
            {
                current.push_str(" | ");
            }
            current.push_str(&piece.markdown());
        } else {
            if piece.first_line().is_some_and(|l| l > last_line + 1) && !out.is_empty() {
                out.push(String::new());
            }
            let body = format!("{}{}", piece.line_start(), piece.markdown());
            out.push(if in_table && piece.element != "table_align" {
                format!("| {body}")
            } else {
                body
            });
        }
        line = piece.first_line();
        last_line = piece.last_line().unwrap_or(last_line + 1);
        last_column = piece.columns.map_or(0, |c| c.1);
    }
    close_table_rows(&mut out);
    out.join("\n")
}

/// The lines of tables: the header above each `table_align` row and the
/// rows that follow it without a gap.
fn table_lines(pieces: &[Piece]) -> Vec<usize> {
    let mut lines: Vec<usize> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        if piece.element != "table_align" {
            continue;
        }
        let Some(align) = piece.first_line() else {
            continue;
        };
        lines.extend([align.saturating_sub(1), align]);
        let mut next = align + 1;
        for later in &pieces[i + 1..] {
            match later.first_line() {
                Some(l) if l == next => {
                    lines.push(l);
                    next += 1;
                }
                Some(l) if l + 1 == next => {}
                _ => break,
            }
        }
    }
    lines
}

/// End each header and row of a table with ` |`.
fn close_table_rows(out: &mut [String]) {
    for line in out.iter_mut().filter(|l| l.starts_with("| ")) {
        line.push_str(" |");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `from md` row: `[element, content, start line, start column, end
    /// line, end column]` and attributes.
    fn row(element: &str, content: &str, span: [i64; 4], attributes: &[(&str, Value)]) -> Value {
        let point = |line, column| {
            let mut r = Record::new();
            r.push("line", Value::test_int(line));
            r.push("column", Value::test_int(column));
            Value::test_record(r)
        };
        let mut content_span = Record::new();
        content_span.push("start", point(span[0], span[1]));
        content_span.push("end", point(span[2], span[3]));
        let mut r = Record::new();
        r.push("element", Value::test_string(element));
        r.push("content", Value::test_string(content));
        r.push("content_span", Value::test_record(content_span));
        if !attributes.is_empty() {
            let attrs: Record = attributes
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect();
            r.push("attributes", Value::test_record(attrs));
        }
        Value::test_record(r)
    }

    /// The rows `from md` gives for [`SOURCE`] (nushell 0.117).
    fn rows() -> Vec<Value> {
        let int = Value::test_int;
        let yes = Value::test_bool;
        vec![
            row(
                "text",
                "Title",
                [1, 3, 1, 8],
                &[("depth", int(1)), ("level", int(1))],
            ),
            row("text", "Some ", [3, 1, 3, 6], &[]),
            row("text", "em", [3, 7, 3, 9], &[]),
            row("text", " and ", [3, 10, 3, 15], &[]),
            row("code_inline", "code", [3, 15, 3, 21], &[]),
            row("text", " and a ", [3, 21, 3, 28], &[]),
            row(
                "text",
                "link",
                [3, 29, 3, 33],
                &[("url", Value::test_string("http://x.y"))],
            ),
            row("text", ".", [3, 46, 3, 47], &[]),
            row(
                "text",
                "one",
                [5, 3, 5, 6],
                &[("level", int(0)), ("ordered", yes(false))],
            ),
            row(
                "text",
                "nested",
                [6, 5, 6, 11],
                &[("level", int(1)), ("ordered", yes(false))],
            ),
            row(
                "text",
                "first",
                [8, 4, 8, 9],
                &[("level", int(0)), ("ordered", yes(true))],
            ),
            row(
                "code",
                "fn main() {}",
                [10, 1, 12, 4],
                &[("lang", Value::test_string("rust"))],
            ),
            row("text", "a", [14, 3, 14, 4], &[]),
            row("text", "b", [14, 7, 14, 8], &[]),
            row(
                "table_align",
                "",
                [15, 1, 15, 1],
                &[("align", Value::test_string("---,---"))],
            ),
            row("text", "1", [16, 3, 16, 4], &[]),
            row("text", "2", [16, 7, 16, 8], &[]),
            row("Horizontal_rule", "", [18, 1, 18, 4], &[]),
            row(
                "image",
                "",
                [20, 1, 20, 14],
                &[
                    ("url", Value::test_string("p.png")),
                    ("alt", Value::test_string("img")),
                ],
            ),
        ]
    }

    const SOURCE: &str = "# Title\n\nSome *em* and `code` and a [link](http://x.y).\n\n- one\n  \
- nested\n\n1. first\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 \
|\n\n---\n\n![img](p.png)";

    #[test]
    fn from_md_rows_are_recognized() {
        assert!(is_rows(&Value::test_list(rows())));
        assert!(!is_rows(&Value::test_list(Vec::new())));
        assert!(!is_rows(&Value::test_string("# Title")));
        let mut other = Record::new();
        other.push("name", Value::test_string("README.md"));
        assert!(!is_rows(&Value::test_list(vec![Value::test_record(other)])));
    }

    #[test]
    fn with_the_file_the_rows_lines_come_back_as_written() {
        assert_eq!(source_lines(&rows(), SOURCE).as_deref(), Some(SOURCE));
    }

    #[test]
    fn rows_a_filter_kept_show_only_their_lines() {
        let all = rows();
        let kept = [all[0].clone(), all[11].clone()];
        assert_eq!(
            source_lines(&kept, SOURCE).as_deref(),
            Some("# Title\n\n```rust\nfn main() {}\n```")
        );
    }

    #[test]
    fn edited_rows_fall_back() {
        let mut edited = rows();
        edited[0] = row(
            "text",
            "Another title",
            [1, 3, 1, 8],
            &[("depth", Value::test_int(1))],
        );
        assert_eq!(source_lines(&edited, SOURCE), None);
    }

    #[test]
    fn rows_past_the_end_of_the_file_fall_back() {
        let far = [row("text", "x", [99, 1, 99, 2], &[])];
        assert_eq!(source_lines(&far, SOURCE), None);
    }

    #[test]
    fn without_the_file_the_rows_are_put_back_together() {
        let expected = "# Title\n\nSome em and `code` and a [link](http://x.y).\n\n- one\n  \
- nested\n\n1. first\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 \
|\n\n---\n\n![img](p.png)";
        assert_eq!(rebuild(&rows()), expected);
    }
}
