//! File names colored the way Nushell's `ls` colors them: from
//! `$env.LS_COLORS`, or Nushell's own defaults when it isn't set. When
//! `$env.config.ls.use_ls_colors` is off there is no [`FileColors`] at all.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lscolors::{Indicator, LsColors};
use nu_protocol::Value;

use super::paint::Style;
use super::text;

/// Most files a [`NameStyles`] remembers. Past it, it starts over, so a
/// window that walks through many folders doesn't keep every name it drew.
const MAX_REMEMBERED: usize = 4096;

/// The file a row's cell names, as the colors need it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileRef {
    target: String,
    kind: Option<String>,
}

impl FileRef {
    /// Where the file is: the row's `path` column when the cell is its
    /// `name`, which may hold only the base name (as `demo disk`'s does),
    /// else the cell itself.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The row's `type` (`dir`, `symlink`, `file`), which stands in for the
    /// file when it can't be read.
    pub fn kind(&self) -> Option<&str> {
        self.kind.as_deref()
    }
}

/// Whether `column` of `row` holds paths: the rows' pipeline metadata says
/// so, or it is a `name` beside a `type`, as in `ls` rows that reached the
/// widget without metadata (`--data`, or a hook's new data).
///
/// # Arguments
///
/// * `column` - the column name
/// * `row` - a row of the widget
/// * `path_columns` - the columns the rows' pipeline metadata marks as
///   paths; empty when the rows didn't come straight from a pipeline
pub fn is_path_column(column: &str, row: &Value, path_columns: &[String]) -> bool {
    path_columns.iter().any(|c| c == column)
        || (column == "name" && row.as_record().is_ok_and(|record| record.contains("type")))
}

/// The file the cell `column` of `row` names, for a column that holds
/// paths (see [`is_path_column`]).
///
/// # Returns
///
/// The file, or `None` when the cell isn't text.
pub fn file_ref(column: &str, row: &Value) -> Option<FileRef> {
    let record = row.as_record().ok()?;
    let cell = |name: &str| record.get(name).and_then(|v| v.as_str().ok());
    let target = match (column, cell("path")) {
        ("name", Some(path)) => path,
        _ => cell(column)?,
    };
    Some(FileRef {
        target: target.to_owned(),
        kind: cell("type").map(str::to_owned),
    })
}

/// The file a list item shows, when the column it shows holds paths.
///
/// # Arguments
///
/// * `item` - the list item
/// * `display` - the column the item shows (`--display`), else its first
/// * `path_columns` - as for [`is_path_column`]
///
/// # Returns
///
/// The file, or `None` when the item shows something else.
pub fn item_file(item: &Value, display: Option<&str>, path_columns: &[String]) -> Option<FileRef> {
    let column = match display {
        Some(column) => column,
        None => item.as_record().ok()?.columns().next()?,
    };
    is_path_column(column, item, path_columns)
        .then(|| file_ref(column, item))
        .flatten()
}

/// `LS_COLORS` and the directory relative names are under.
///
/// Cloning is cheap: the parts are shared, so each table, list and tree in
/// the window can hold its own.
#[derive(Debug, Clone)]
pub struct FileColors {
    colors: Arc<LsColors>,
    /// The directory relative names are under: the shell's, which isn't the
    /// plugin process's own.
    cwd: Arc<Path>,
}

impl FileColors {
    /// # Arguments
    ///
    /// * `ls_colors` - `$env.LS_COLORS`, or `None` for Nushell's defaults
    /// * `cwd` - the shell's current directory
    pub fn new(ls_colors: Option<String>, cwd: PathBuf) -> Self {
        Self {
            colors: Arc::new(nu_utils::get_ls_colors(ls_colors)),
            cwd: cwd.into(),
        }
    }

    /// How `ls` draws the file at `target`: by what it is (a directory, a
    /// link, an executable) when it can be read, else by `kind` (a row's
    /// `type`) or its name's pattern (`*.rs`, `README.md`).
    ///
    /// This reads the file's metadata, so callers keep what it returns
    /// instead of asking again on every frame.
    ///
    /// # Arguments
    ///
    /// * `target` - the file, absolute or relative to the shell's directory
    /// * `kind` - the row's `type`, for a file that can't be read
    ///
    /// # Returns
    ///
    /// The style, or `None` when the file is drawn plain.
    pub fn style(&self, target: &str, kind: Option<&str>) -> Option<Style> {
        let path = text::resolve_path(&self.cwd, target);
        let metadata = std::fs::symlink_metadata(&path).ok();
        let style = match (&metadata, kind) {
            (None, Some("dir")) => self.colors.style_for_indicator(Indicator::Directory),
            (None, Some("symlink")) => self.colors.style_for_indicator(Indicator::SymbolicLink),
            _ => self
                .colors
                .style_for_path_with_metadata(&path, metadata.as_ref()),
        };
        style.copied().filter(|style| *style != Style::default())
    }
}

/// [`FileColors::style`] remembered per file. Each lookup asks the file
/// system, and a view draws the same rows over and over (scrolling,
/// hovering, every search keystroke reloading a table).
#[derive(Debug, Clone)]
pub struct NameStyles {
    colors: FileColors,
    /// By target: the `kind` the style was looked up with, and the style.
    seen: HashMap<String, (Option<String>, Option<Style>)>,
}

impl NameStyles {
    /// A cache in front of `colors`, empty to start.
    pub fn new(colors: FileColors) -> Self {
        Self {
            colors,
            seen: HashMap::new(),
        }
    }

    /// How `ls` draws the file at `target`; see [`FileColors::style`]. The
    /// answer is kept until a row names the file with another `kind`, as
    /// `ls` rows do after the file turns into a directory or a link.
    ///
    /// # Arguments
    ///
    /// * `target` - the file, absolute or relative to the shell's directory
    /// * `kind` - the row's `type`, for a file that can't be read
    ///
    /// # Returns
    ///
    /// The style, or `None` when the file is drawn plain.
    pub fn style(&mut self, target: &str, kind: Option<&str>) -> Option<Style> {
        if let Some((seen_kind, style)) = self.seen.get(target)
            && seen_kind.as_deref() == kind
        {
            return *style;
        }
        if self.seen.len() >= MAX_REMEMBERED {
            self.seen.clear();
        }
        let style = self.colors.style(target, kind);
        self.seen
            .insert(target.to_owned(), (kind.map(str::to_owned), style));
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lscolors::Color;
    use nu_protocol::Record;

    /// A directory of its own under the system temp directory, removed
    /// when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("gui-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn foreground(colors: &FileColors, name: &str) -> Option<Color> {
        colors.style(name, None).and_then(|s| s.foreground)
    }

    #[test]
    fn nushell_defaults_color_by_kind_then_by_name() {
        let tmp = TempDir::new("ls-defaults");
        std::fs::create_dir(tmp.0.join("src")).expect("dir");
        let colors = FileColors::new(None, tmp.0.clone());

        assert_eq!(foreground(&colors, "src"), Some(Color::Fixed(81)));
        // No file is needed to color by name.
        assert_eq!(foreground(&colors, "main.rs"), Some(Color::Fixed(48)));
        let readme = colors.style("README.md", None).expect("README is colored");
        assert_eq!(readme.foreground, Some(Color::Fixed(16)));
        assert_eq!(readme.background, Some(Color::Fixed(186)));
        assert_eq!(colors.style("plain", None), None, "fi=0 draws plain");
    }

    #[test]
    fn ls_colors_from_the_shell_replace_the_defaults() {
        let tmp = TempDir::new("ls-custom");
        std::fs::create_dir(tmp.0.join("src")).expect("dir");
        let colors = FileColors::new(Some("di=1;31:*.md=38;2;1;2;3".into()), tmp.0.clone());

        let dir = colors.style("src", None).expect("dirs are colored");
        assert_eq!(dir.foreground, Some(Color::Red));
        assert!(dir.font_style.bold);
        assert_eq!(foreground(&colors, "notes.md"), Some(Color::RGB(1, 2, 3)));
        assert_eq!(colors.style("main.rs", None), None);
    }

    #[test]
    fn paths_come_from_metadata_or_a_name_beside_a_type() {
        let metadata = vec!["file".to_string()];
        let mut ls_row = Record::new();
        ls_row.push("name", Value::test_string("a.rs"));
        ls_row.push("type", Value::test_string("file"));
        let ls_row = Value::test_record(ls_row);
        let mut ps_row = Record::new();
        ps_row.push("name", Value::test_string("nu"));
        let ps_row = Value::test_record(ps_row);

        assert!(is_path_column("file", &ps_row, &metadata));
        assert!(!is_path_column("file", &ps_row, &[]), "no metadata");
        assert!(is_path_column("name", &ls_row, &[]));
        assert!(!is_path_column("name", &ps_row, &metadata));
        assert!(!is_path_column("type", &ls_row, &metadata));

        let a_rs = FileRef {
            target: "a.rs".into(),
            kind: Some("file".into()),
        };
        assert_eq!(item_file(&ls_row, None, &[]), Some(a_rs));
        assert_eq!(item_file(&ls_row, Some("type"), &[]), None);
        assert_eq!(item_file(&ps_row, None, &[]), None);
        assert_eq!(
            item_file(&ps_row, None, &["name".into()]).map(|f| f.target),
            Some("nu".into())
        );
        assert_eq!(
            item_file(&Value::test_string("a.rs"), None, &metadata),
            None
        );
    }

    #[test]
    fn a_name_beside_a_path_is_the_file_at_that_path() {
        // `demo disk`'s rows: a base name, and where the file really is.
        let elsewhere = TempDir::new("ls-elsewhere");
        std::fs::create_dir(elsewhere.0.join("photos")).expect("dir");
        let cwd = TempDir::new("ls-cwd");
        let colors = FileColors::new(None, cwd.0.clone());
        let mut row = Record::new();
        row.push("name", Value::test_string("photos"));
        row.push("type", Value::test_string("dir"));
        row.push(
            "path",
            Value::test_string(elsewhere.0.join("photos").to_string_lossy()),
        );
        let file = file_ref("name", &Value::test_record(row)).expect("a name");
        assert!(file.target().ends_with("photos") && file.target() != "photos");
        let style = colors.style(file.target(), file.kind());
        assert_eq!(style.and_then(|s| s.foreground), Some(Color::Fixed(81)));
    }

    #[test]
    fn a_rows_type_stands_in_for_a_file_that_isnt_there() {
        let colors = FileColors::new(None, PathBuf::from("/no/such/dir"));
        let as_dir = colors.style("gone", Some("dir"));
        assert_eq!(as_dir.and_then(|s| s.foreground), Some(Color::Fixed(81)));
        assert_eq!(colors.style("gone", Some("file")), None);
    }

    #[test]
    fn name_styles_ask_the_file_system_once_per_name_and_kind() {
        let tmp = TempDir::new("ls-memo");
        let colors = FileColors::new(None, tmp.0.clone());
        let mut names = NameStyles::new(colors.clone());
        assert_eq!(names.style("later", Some("file")), None);
        std::fs::create_dir(tmp.0.join("later")).expect("dir");
        assert_eq!(
            names.style("later", Some("file")),
            None,
            "the answer is kept"
        );
        assert!(colors.style("later", None).is_some());
        assert!(
            names.style("later", Some("dir")).is_some(),
            "a row that names it with another type looks again"
        );
    }

    #[test]
    fn name_styles_start_over_when_full() {
        let tmp = TempDir::new("ls-full");
        let mut names = NameStyles::new(FileColors::new(None, tmp.0.clone()));
        for n in 0..MAX_REMEMBERED {
            names.style(&n.to_string(), None);
        }
        assert_eq!(names.seen.len(), MAX_REMEMBERED);
        names.style("one more", None);
        assert_eq!(names.seen.len(), 1);
    }
}
