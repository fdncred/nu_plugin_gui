//! Turning values into display text, and the default preview.

use std::io::Read;
use std::path::{Path, PathBuf};

use nu_protocol::{Config, Record, Span, Value};

/// One-line text for a value: strings as-is, nested values abbreviated
/// (`[list 3 items]`) and dates as `table` shows them, everything else as
/// `to text` would print it.
pub fn cell_text(value: &Value, config: &Config) -> String {
    match value {
        Value::String { val, .. } => val.clone(),
        Value::Nothing { .. } => String::new(),
        // Dates take `datetime_format.table`, or read as "2 days ago", as
        // `table` shows them.
        Value::Record { .. } | Value::List { .. } | Value::Date { .. } => {
            value.to_abbreviated_string(config)
        }
        other => other.to_expanded_string(", ", config),
    }
}

/// What a value is, without walking it: `12 rows`, `a record of 3
/// fields`, or a plain value's type. `Value::get_type` would visit every
/// item of a list to name its type.
pub fn shape(value: &Value) -> String {
    match value {
        Value::List { vals, .. } => format!("{} rows", vals.len()),
        Value::Record { val, .. } => format!("a record of {} fields", val.len()),
        other => other.get_type().to_string(),
    }
}

/// Multi-line text for a value: strings as-is, records as `key: value`
/// lines, lists one item per line, everything else as one line.
pub fn block_text(value: &Value, config: &Config) -> String {
    match value {
        Value::String { val, .. } => val.clone(),
        Value::Record { val, .. } => val
            .iter()
            .map(|(k, v)| format!("{k}: {}", cell_text(v, config)))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::List { vals, .. } => vals
            .iter()
            .map(|v| cell_text(v, config))
            .collect::<Vec<_>>()
            .join("\n"),
        other => cell_text(other, config),
    }
}

/// Rows of a value as a table shows them: a list as-is, a lone record
/// transposed into `{column, value}` rows, anything else as one row.
pub fn rows_of(value: &Value) -> Vec<Value> {
    match value {
        Value::List { vals, .. } => vals.to_vec(),
        Value::Nothing { .. } => Vec::new(),
        Value::Record { val, .. } => val
            .iter()
            .map(|(k, v)| {
                let mut row = Record::new();
                row.push("column", Value::string(k.clone(), Span::unknown()));
                row.push("value", v.clone());
                Value::record(row, Span::unknown())
            })
            .collect(),
        other => vec![other.clone()],
    }
}

/// Column names of a list of rows: every record key in first-seen order,
/// or `value` when no row is a record.
pub fn columns_of(rows: &[Value]) -> Vec<String> {
    let mut cols: Vec<String> = Vec::new();
    for row in rows {
        if let Value::Record { val, .. } = row {
            for k in val.columns() {
                if !cols.iter().any(|c| c == k) {
                    cols.push(k.clone());
                }
            }
        }
    }
    if cols.is_empty() && !rows.is_empty() {
        cols.push("value".into());
    }
    cols
}

/// The cell of `row` in `column`; a non-record row is its own `value` cell.
pub fn cell<'a>(row: &'a Value, column: &str) -> Option<&'a Value> {
    match row {
        Value::Record { val, .. } => val.get(column),
        other if column == "value" => Some(other),
        _ => None,
    }
}

/// The text an item of a select, radio or list shows: its `--display`
/// column, or the item itself.
pub fn item_text(item: &Value, display: Option<&str>, config: &Config) -> String {
    item_value(item, display)
        .map(|v| cell_text(v, config))
        .unwrap_or_default()
}

/// The value an item of a list, select or radio shows: its `display`
/// column, a record's first column, or the item itself.
pub fn item_value<'a>(item: &'a Value, display: Option<&str>) -> Option<&'a Value> {
    match (display, item) {
        (Some(col), Value::Record { val, .. }) => val.get(col),
        (None, Value::Record { val, .. }) => val.values().next(),
        _ => Some(item),
    }
}

/// The file a row names: a string, or a record's `name` or `path` column.
pub fn path_of(row: &Value) -> Option<String> {
    match row {
        Value::String { val, .. } => Some(val.clone()),
        Value::Record { val, .. } => ["path", "name"]
            .iter()
            .find_map(|k| val.get(*k).and_then(|v| v.as_str().ok().map(String::from))),
        _ => None,
    }
}

/// What `gui preview` shows for a row without a closure: the named file's
/// text (first `max_bytes`), a directory listing, or the row itself.
pub fn preview_text(row: &Value, cwd: &Path, max_bytes: usize, config: &Config) -> String {
    if row.is_nothing() {
        return String::new();
    }
    if let Some(name) = path_of(row) {
        let path = resolve_path(cwd, &name);
        if path.is_dir() {
            return dir_listing(&path);
        }
        if path.is_file() {
            return file_head(&path, max_bytes);
        }
    }
    block_text(row, config)
}

/// The file `gui preview` shows the text of for `row`.
///
/// # Arguments
///
/// * `row` - what the preview shows: a path, or a row with a `path` or
///   `name` column
/// * `cwd` - the shell's directory, which relative names are under
///
/// # Returns
///
/// The file the row names, or `None` when it names no file (nothing, a
/// folder, or a path that isn't there).
pub fn preview_file(row: &Value, cwd: &Path) -> Option<PathBuf> {
    let path = resolve_path(cwd, &path_of(row)?);
    path.is_file().then_some(path)
}

/// Whether the file at `path` is Markdown, which a preview shows rendered.
///
/// # Arguments
///
/// * `path` - the file, whose extension says
///
/// # Returns
///
/// `true` for a `.md` or `.markdown` file, in any case.
pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}

/// `name` relative to `cwd`, unless it is absolute. A leading `~` is the
/// home directory.
pub fn resolve_path(cwd: &Path, name: &str) -> PathBuf {
    let expanded = match name.strip_prefix("~") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(rest.trim_start_matches('/')))
            .unwrap_or_else(|| PathBuf::from(name)),
        _ => PathBuf::from(name),
    };
    if expanded.is_absolute() {
        expanded
    } else {
        cwd.join(expanded)
    }
}

fn dir_listing(path: &Path) -> String {
    let Ok(entries) = std::fs::read_dir(path) else {
        return format!("cannot read directory {}", path.display());
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    names.sort();
    names.join("\n")
}

fn file_head(path: &Path, max_bytes: usize) -> String {
    let Ok(file) = std::fs::File::open(path) else {
        return format!("cannot open {}", path.display());
    };
    let mut buf = Vec::new();
    if file.take(max_bytes as u64).read_to_end(&mut buf).is_err() {
        return format!("cannot read {}", path.display());
    }
    if buf.contains(&0) {
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        return format!("binary file, {len} bytes");
    }
    String::from_utf8_lossy(&buf).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lone_record_is_transposed() {
        let mut r = Record::new();
        r.push("a", Value::test_int(1));
        r.push("b", Value::test_int(2));
        let rows = rows_of(&Value::test_record(r));
        assert_eq!(rows.len(), 2);
        assert_eq!(columns_of(&rows), ["column", "value"]);
    }

    #[test]
    fn primitives_get_a_value_column() {
        let rows = rows_of(&Value::test_list(vec![
            Value::test_int(1),
            Value::test_int(2),
        ]));
        assert_eq!(columns_of(&rows), ["value"]);
        assert_eq!(cell(&rows[1], "value"), Some(&Value::test_int(2)));
    }

    #[test]
    fn a_preview_names_a_file_only_when_one_is_there() {
        let cwd = std::env::temp_dir();
        let name = format!("gui-preview-{}.txt", std::process::id());
        std::fs::write(cwd.join(&name), "x").expect("write");
        let mut row = Record::new();
        row.push("name", Value::test_string(&name));
        let found = preview_file(&Value::test_record(row), &cwd);
        let _ = std::fs::remove_file(cwd.join(&name));
        assert_eq!(found, Some(cwd.join(&name)));
        assert_eq!(
            preview_file(&Value::test_string("no-such-file"), &cwd),
            None
        );
        assert_eq!(
            preview_file(&Value::test_string("."), &cwd),
            None,
            "a folder"
        );
    }

    #[test]
    fn preview_of_a_non_file_shows_the_row() {
        let mut r = Record::new();
        r.push("event", Value::test_string("enter"));
        let text = preview_text(
            &Value::test_record(r),
            Path::new("/"),
            1024,
            &Config::default(),
        );
        assert_eq!(text, "event: enter");
    }

    #[test]
    fn markdown_is_told_by_its_extension() {
        assert!(is_markdown(Path::new("README.md")));
        assert!(is_markdown(Path::new("docs/Guide.MARKDOWN")));
        assert!(!is_markdown(Path::new("notes.txt")));
        assert!(!is_markdown(Path::new("md")));
    }
}
