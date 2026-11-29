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

/// The file a row's cell names, as the colors need it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileRef {
    /// Where the file is: the row's `path` column when the cell is its
    /// `name`, which may hold only the base name (as `demo disk`'s does),
    /// else the cell itself.
    pub target: String,
    /// The row's `type` (`dir`, `symlink`, `file`), which stands in for the
    /// file when it can't be read.
    pub kind: Option<String>,
}

/// `LS_COLORS` and what it takes to find and color the paths in rows.
///
/// Cloning is cheap: the parts are shared, so each table, list and tree in
/// the window can hold its own.
#[derive(Debug, Clone)]
pub struct FileColors {
    colors: Arc<LsColors>,
    /// The directory relative names are under: the shell's, which isn't the
    /// plugin process's own.
    cwd: Arc<Path>,
    /// Columns pipeline metadata marks as paths (`ls` marks `name`).
    path_columns: Arc<[String]>,
}

impl FileColors {
    /// # Arguments
    ///
    /// * `ls_colors` - `$env.LS_COLORS`, or `None` for Nushell's defaults
    /// * `cwd` - the shell's current directory
    /// * `path_columns` - the columns the pipeline's metadata marks as paths
    pub fn new(ls_colors: Option<String>, cwd: PathBuf, path_columns: Vec<String>) -> Self {
        Self {
            colors: Arc::new(nu_utils::get_ls_colors(ls_colors)),
            cwd: cwd.into(),
            path_columns: path_columns.into(),
        }
    }

    /// Whether `column` of `row` holds paths: the pipeline's metadata says
    /// so, or it is a `name` beside a `type`, as in `ls` rows that reached
    /// the widget without metadata (`--data`, or a hook's new data).
    pub fn is_path_column(&self, column: &str, row: &Value) -> bool {
        self.path_columns.iter().any(|c| c == column)
            || (column == "name" && row.as_record().is_ok_and(|record| record.contains("type")))
    }

    /// The file the cell `column` of `row` names, when that column holds
    /// paths.
    pub fn file_ref(&self, column: &str, row: &Value) -> Option<FileRef> {
        if !self.is_path_column(column, row) {
            return None;
        }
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

    /// The file a list item shows, when the column it shows (`--display`,
    /// else its first) holds paths.
    pub fn item_file(&self, item: &Value, display: Option<&str>) -> Option<FileRef> {
        let column = match display {
            Some(column) => column,
            None => item.as_record().ok()?.columns().next()?,
        };
        self.file_ref(column, item)
    }

    /// How `ls` draws the file at `target`: by what it is (a directory, a
    /// link, an executable) when it can be read, else by `kind` (a row's
    /// `type`) or its name's pattern (`*.rs`, `README.md`). `None` when it is
    /// drawn plain.
    ///
    /// This reads the file's metadata, so callers keep what it returns
    /// instead of asking again on every frame.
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
    seen: HashMap<String, Option<Style>>,
}

impl NameStyles {
    /// A cache in front of `colors`, empty to start.
    pub fn new(colors: FileColors) -> Self {
        Self {
            colors,
            seen: HashMap::new(),
        }
    }

    /// The colors and path rules the cache asks.
    pub fn colors(&self) -> &FileColors {
        &self.colors
    }

    /// How `ls` draws the file at `target`; see [`FileColors::style`]. The
    /// first answer for a target is kept.
    pub fn style(&mut self, target: &str, kind: Option<&str>) -> Option<Style> {
        if let Some(style) = self.seen.get(target) {
            return *style;
        }
        let style = self.colors.style(target, kind);
        self.seen.insert(target.to_owned(), style);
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
        let colors = FileColors::new(None, tmp.0.clone(), Vec::new());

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
        let colors = FileColors::new(
            Some("di=1;31:*.md=38;2;1;2;3".into()),
            tmp.0.clone(),
            vec![],
        );

        let dir = colors.style("src", None).expect("dirs are colored");
        assert_eq!(dir.foreground, Some(Color::Red));
        assert!(dir.font_style.bold);
        assert_eq!(foreground(&colors, "notes.md"), Some(Color::RGB(1, 2, 3)));
        assert_eq!(colors.style("main.rs", None), None);
    }

    #[test]
    fn paths_come_from_metadata_or_a_name_beside_a_type() {
        let colors = FileColors::new(None, PathBuf::from("/"), vec!["file".into()]);
        let mut ls_row = Record::new();
        ls_row.push("name", Value::test_string("a.rs"));
        ls_row.push("type", Value::test_string("file"));
        let ls_row = Value::test_record(ls_row);
        let mut ps_row = Record::new();
        ps_row.push("name", Value::test_string("nu"));
        let ps_row = Value::test_record(ps_row);

        assert!(colors.is_path_column("file", &ps_row));
        assert!(colors.is_path_column("name", &ls_row));
        assert!(!colors.is_path_column("name", &ps_row));
        assert!(!colors.is_path_column("type", &ls_row));

        let a_rs = FileRef {
            target: "a.rs".into(),
            kind: Some("file".into()),
        };
        assert_eq!(colors.item_file(&ls_row, None), Some(a_rs));
        assert_eq!(colors.item_file(&ls_row, Some("type")), None);
        assert_eq!(colors.item_file(&ps_row, None), None);
        assert_eq!(colors.item_file(&Value::test_string("a.rs"), None), None);
    }

    #[test]
    fn a_name_beside_a_path_is_the_file_at_that_path() {
        // `demo disk`'s rows: a base name, and where the file really is.
        let elsewhere = TempDir::new("ls-elsewhere");
        std::fs::create_dir(elsewhere.0.join("photos")).expect("dir");
        let cwd = TempDir::new("ls-cwd");
        let colors = FileColors::new(None, cwd.0.clone(), Vec::new());
        let mut row = Record::new();
        row.push("name", Value::test_string("photos"));
        row.push("type", Value::test_string("dir"));
        row.push(
            "path",
            Value::test_string(elsewhere.0.join("photos").to_string_lossy()),
        );
        let file = colors
            .file_ref("name", &Value::test_record(row))
            .expect("name is a path column");
        assert!(file.target.ends_with("photos") && file.target != "photos");
        let style = colors.style(&file.target, file.kind.as_deref());
        assert_eq!(style.and_then(|s| s.foreground), Some(Color::Fixed(81)));
    }

    #[test]
    fn a_rows_type_stands_in_for_a_file_that_isnt_there() {
        let colors = FileColors::new(None, PathBuf::from("/no/such/dir"), Vec::new());
        let as_dir = colors.style("gone", Some("dir"));
        assert_eq!(as_dir.and_then(|s| s.foreground), Some(Color::Fixed(81)));
        assert_eq!(colors.style("gone", Some("file")), None);
    }

    #[test]
    fn name_styles_ask_the_file_system_once_per_name() {
        let tmp = TempDir::new("ls-memo");
        let mut names = NameStyles::new(FileColors::new(None, tmp.0.clone(), Vec::new()));
        assert_eq!(names.style("later", None), None);
        std::fs::create_dir(tmp.0.join("later")).expect("dir");
        assert_eq!(names.style("later", None), None, "the first answer is kept");
        assert!(names.colors().style("later", None).is_some());
    }
}
