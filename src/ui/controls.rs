//! GPUI delegates for the data widgets: rows for `gui table`, items for
//! `gui list`. Both hold display text for the visible rows plus each row's
//! index in the widget's full data, which is what the session works in.
//! File names in them are drawn in their `LS_COLORS`, looked up the first
//! time a row is drawn; a table's other cells and its headers take
//! `color_config`'s colors, as `table` draws them.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::component::checkbox::Checkbox;
use gpui::component::list::{ListDelegate, ListItem, ListState};
use gpui::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui::component::{ActiveTheme as _, IndexPath, h_flex};
use gpui::prelude::FluentBuilder as _;
use gpui::{App, Context, IntoElement, ParentElement, Styled, Window, div, px};
use nu_protocol::{Config, Value};

use crate::model::ls_colors::{self, FileColors, FileRef, NameStyles};
use crate::model::text;
use crate::model::type_colors::TypeColors;
use crate::ui::style::{self, Backdrop, Surface};

/// Toggle a check box: the row's index in the full data and its new state.
pub type OnCheck = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;

/// The rows a table or list loads.
#[derive(Debug, Clone, Copy)]
pub struct Rows<'a> {
    all: &'a [Value],
    visible: &'a [usize],
    path_columns: &'a [String],
}

impl<'a> Rows<'a> {
    /// # Arguments
    ///
    /// * `all` - every row of the widget, before search filtering
    /// * `visible` - the indexes into `all` of the rows the searches let
    ///   through, in order
    /// * `path_columns` - the columns the rows' pipeline metadata marks as
    ///   paths; empty when the rows didn't come straight from a pipeline
    pub fn new(all: &'a [Value], visible: &'a [usize], path_columns: &'a [String]) -> Self {
        Self {
            all,
            visible,
            path_columns,
        }
    }

    /// The visible rows with their indexes into all of them. An index past
    /// the end is skipped.
    fn shown(self) -> impl Iterator<Item = (usize, &'a Value)> {
        self.visible
            .iter()
            .filter_map(move |i| self.all.get(*i).map(|row| (*i, row)))
    }
}

/// Rows of a `gui table`.
pub struct RowsDelegate {
    pub columns: Vec<String>,
    widths: Vec<f32>,
    /// Display text per visible row and column.
    cells: Vec<Vec<String>>,
    /// The cell values, for sorting by value instead of by text.
    raw: Vec<Vec<Value>>,
    /// Each visible row's index in the full data.
    pub source: Vec<usize>,
    /// The order rows arrived in, to undo a sort.
    original: Vec<usize>,
    numeric: Vec<bool>,
    /// The file each visible row's cells name, by column, for the cells
    /// drawn in their `LS_COLORS`. Empty when no column holds paths.
    files: Vec<Vec<Option<FileRef>>>,
    names: Option<NameStyles>,
    types: Arc<TypeColors>,
    /// What the cells are drawn over, for the current theme.
    backdrop: Option<Backdrop>,
    pub multi: bool,
    pub checked: BTreeSet<usize>,
    pub on_check: Option<OnCheck>,
}

impl RowsDelegate {
    /// `colors` is `None` when file names are drawn plain.
    pub fn new(
        multi: bool,
        on_check: Option<OnCheck>,
        colors: Option<FileColors>,
        types: Arc<TypeColors>,
    ) -> Self {
        Self {
            columns: Vec::new(),
            widths: Vec::new(),
            cells: Vec::new(),
            raw: Vec::new(),
            source: Vec::new(),
            original: Vec::new(),
            numeric: Vec::new(),
            files: Vec::new(),
            names: colors.map(NameStyles::new),
            types,
            backdrop: None,
            multi,
            checked: BTreeSet::new(),
            on_check,
        }
    }

    /// Load the visible rows.
    ///
    /// # Arguments
    ///
    /// * `rows` - the widget's rows and which of them show
    /// * `wanted` - the columns to show, in order; `None` for every column
    /// * `config` - how values print
    /// * `font_size` - the window's font size, for the column widths
    pub fn load(
        &mut self,
        rows: Rows<'_>,
        wanted: Option<&[String]>,
        config: &Config,
        font_size: f32,
    ) {
        self.columns = match wanted {
            Some(cols) => cols.to_vec(),
            None => text::columns_of(rows.all),
        };
        let nothing = Value::nothing(nu_protocol::Span::unknown());
        let (source, raw): (Vec<usize>, Vec<Vec<Value>>) = rows
            .shown()
            .map(|(i, row)| {
                let cells = self
                    .columns
                    .iter()
                    .map(|c| {
                        text::cell(row, c)
                            .cloned()
                            .unwrap_or_else(|| nothing.clone())
                    })
                    .collect();
                (i, cells)
            })
            .unzip();
        self.raw = raw;
        self.cells = self
            .raw
            .iter()
            .map(|row| row.iter().map(|v| text::cell_text(v, config)).collect())
            .collect();
        self.source = source;
        self.original = (0..self.source.len()).collect();
        self.files = self.load_files(rows);
        self.numeric = (0..self.columns.len())
            .map(|c| {
                self.raw.iter().take(50).all(|row| {
                    matches!(
                        row.get(c),
                        Some(
                            Value::Int { .. }
                                | Value::Float { .. }
                                | Value::Filesize { .. }
                                | Value::Duration { .. }
                                | Value::Nothing { .. }
                        )
                    )
                }) && !self.raw.is_empty()
            })
            .collect();
        self.widths = self
            .columns
            .iter()
            .enumerate()
            .map(|(c, name)| {
                let cells: Vec<&str> = self.cells.iter().map(|r| r[c].as_str()).collect();
                crate::ui::style::column_width(name, &cells, font_size)
            })
            .collect();
    }

    /// The files the visible rows name, for the columns that hold paths in
    /// the first of them. Empty when file names are drawn plain or no column
    /// holds paths; otherwise one entry per loaded row.
    fn load_files(&self, rows: Rows<'_>) -> Vec<Vec<Option<FileRef>>> {
        if self.names.is_none() {
            return Vec::new();
        }
        let Some((_, first)) = rows.shown().next() else {
            return Vec::new();
        };
        let paths: Vec<bool> = self
            .columns
            .iter()
            .map(|c| ls_colors::is_path_column(c, first, rows.path_columns))
            .collect();
        if !paths.contains(&true) {
            return Vec::new();
        }
        rows.shown()
            .map(|(_, row)| {
                self.columns
                    .iter()
                    .zip(&paths)
                    .map(|(column, is_path)| {
                        is_path.then(|| ls_colors::file_ref(column, row)).flatten()
                    })
                    .collect()
            })
            .collect()
    }

    /// Position of the row with full-data index `source` among the visible rows.
    pub fn position_of(&self, source: usize) -> Option<usize> {
        self.source.iter().position(|s| *s == source)
    }

    /// Offset of data columns: the check box column comes first with --multi.
    fn offset(&self) -> usize {
        usize::from(self.multi)
    }
}

impl TableDelegate for RowsDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len() + self.offset()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.cells.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        if self.multi && col_ix == 0 {
            return Column::new("__check", "").width(px(36.)).resizable(false);
        }
        let c = col_ix - self.offset();
        let name = self.columns.get(c).cloned().unwrap_or_default();
        let col = Column::new(name.clone(), name)
            .width(px(self.widths.get(c).copied().unwrap_or(100.)))
            .sortable();
        if self.numeric.get(c).copied().unwrap_or(false) {
            col.text_right()
        } else {
            col
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        if self.multi && col_ix == 0 {
            let source = self.source.get(row_ix).copied().unwrap_or(0);
            let on_check = self.on_check.clone();
            return div()
                .child(
                    Checkbox::new(("check", row_ix))
                        .checked(self.checked.contains(&source))
                        .on_click(move |on: &bool, window, cx| {
                            if let Some(f) = &on_check {
                                f(source, *on, window, cx);
                            }
                        }),
                )
                .into_any_element();
        }
        let c = col_ix - self.offset();
        let text = self
            .cells
            .get(row_ix)
            .and_then(|r| r.get(c))
            .cloned()
            .unwrap_or_default();
        let value = self.raw.get(row_ix).and_then(|r| r.get(c));
        let file = self.files.get(row_ix).and_then(|r| r.get(c)?.as_ref());
        let cell_style = match (&mut self.names, file) {
            (Some(names), Some(file)) => names.style(file.target(), file.kind()),
            _ => value.and_then(|v| self.types.style(v)),
        };
        let theme = cx.theme();
        let backdrop = Backdrop::cached(&mut self.backdrop, Surface::TableRow, theme);
        div()
            .w_full()
            .truncate()
            .when(self.numeric.get(c).copied().unwrap_or(false), |d| {
                d.text_right()
            })
            .child(style::styled_from(text, 0, cell_style, theme, &backdrop))
            .into_any_element()
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let name = self.column(col_ix, cx).name.to_string();
        let header = self.types.named("header");
        let theme = cx.theme();
        let backdrop = Backdrop::new(Surface::TableHeader, theme);
        div()
            .w_full()
            .child(style::styled_from(name, 0, header, theme, &backdrop))
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) {
        if self.multi && col_ix == 0 {
            return;
        }
        let c = col_ix - self.offset();
        let mut order: Vec<usize> = (0..self.cells.len()).collect();
        match sort {
            ColumnSort::Default => order.sort_by_key(|i| self.original[*i]),
            ColumnSort::Ascending | ColumnSort::Descending => {
                order.sort_by(|a, b| {
                    let ord = self.raw[*a][c]
                        .partial_cmp(&self.raw[*b][c])
                        .unwrap_or(std::cmp::Ordering::Equal);
                    if sort == ColumnSort::Descending {
                        ord.reverse()
                    } else {
                        ord
                    }
                });
            }
        }
        self.cells = permute(std::mem::take(&mut self.cells), &order);
        self.raw = permute(std::mem::take(&mut self.raw), &order);
        if !self.files.is_empty() {
            self.files = permute(std::mem::take(&mut self.files), &order);
        }
        self.source = order.iter().map(|i| self.source[*i]).collect();
        self.original = order.iter().map(|i| self.original[*i]).collect();
    }
}

/// `items` in `order`, where `order[i]` is the index of the item that goes
/// at `i`. Moves the items rather than copying them.
fn permute<T>(items: Vec<T>, order: &[usize]) -> Vec<T> {
    let mut slots: Vec<Option<T>> = items.into_iter().map(Some).collect();
    order
        .iter()
        .filter_map(|i| slots.get_mut(*i).and_then(Option::take))
        .collect()
}

/// Items of a `gui list`.
pub struct ItemsDelegate {
    pub items: Vec<String>,
    /// The file each item shows, drawn in its `LS_COLORS`. Empty when file
    /// names are drawn plain.
    files: Vec<Option<FileRef>>,
    names: Option<NameStyles>,
    /// What the items are drawn over, for the current theme.
    backdrop: Option<Backdrop>,
    pub source: Vec<usize>,
    pub selected: Option<IndexPath>,
    pub multi: bool,
    pub checked: BTreeSet<usize>,
    pub on_check: Option<OnCheck>,
}

impl ItemsDelegate {
    /// `colors` is `None` when file names are drawn plain.
    pub fn new(multi: bool, on_check: Option<OnCheck>, colors: Option<FileColors>) -> Self {
        Self {
            items: Vec::new(),
            files: Vec::new(),
            names: colors.map(NameStyles::new),
            backdrop: None,
            source: Vec::new(),
            selected: None,
            multi,
            checked: BTreeSet::new(),
            on_check,
        }
    }

    /// Load the visible items: the text each shows, the file it names and
    /// its index in all of them, in one pass so the three stay in step.
    ///
    /// # Arguments
    ///
    /// * `rows` - the list's items and which of them show
    /// * `display` - the column an item shows (`--display`), else its first
    /// * `config` - how values print
    pub fn load(&mut self, rows: Rows<'_>, display: Option<&str>, config: &Config) {
        let colored = self.names.is_some();
        let count = rows.visible.len();
        self.items = Vec::with_capacity(count);
        self.source = Vec::with_capacity(count);
        self.files = Vec::with_capacity(if colored { count } else { 0 });
        for (i, item) in rows.shown() {
            self.items.push(text::item_text(item, display, config));
            self.source.push(i);
            if colored {
                self.files
                    .push(ls_colors::item_file(item, display, rows.path_columns));
            }
        }
    }

    pub fn position_of(&self, source: usize) -> Option<usize> {
        self.source.iter().position(|s| *s == source)
    }
}

impl ListDelegate for ItemsDelegate {
    type Item = ListItem;

    fn items_count(&self, _section: usize, _cx: &App) -> usize {
        self.items.len()
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let text = self.items.get(ix.row)?.clone();
        let source = self.source.get(ix.row).copied()?;
        let file = self.files.get(ix.row).and_then(Option::as_ref);
        let name_style = match (&mut self.names, file) {
            (Some(names), Some(file)) => names.style(file.target(), file.kind()),
            _ => None,
        };
        let theme = cx.theme();
        let backdrop = Backdrop::cached(&mut self.backdrop, Surface::ListRow, theme);
        let mut row = h_flex().gap_2();
        if self.multi {
            let on_check = self.on_check.clone();
            row = row.child(
                Checkbox::new(("item-check", ix.row))
                    .checked(self.checked.contains(&source))
                    .on_click(move |on: &bool, window, cx| {
                        if let Some(f) = &on_check {
                            f(source, *on, window, cx);
                        }
                    }),
            );
        }
        Some(
            ListItem::new(ix)
                .selected(self.selected == Some(ix))
                .child(row.child(style::styled_from(text, 0, name_style, theme, &backdrop))),
        )
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        self.selected = ix;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use nu_protocol::{Config, Record, Value};

    use super::{ItemsDelegate, Rows, RowsDelegate, permute};
    use crate::model::ls_colors::{FileColors, FileRef};

    fn file_row(name: &str, kind: Option<&str>) -> Value {
        let mut row = Record::new();
        row.push("name", Value::test_string(name));
        if let Some(kind) = kind {
            row.push("type", Value::test_string(kind));
        }
        row.push("size", Value::test_int(1));
        Value::test_record(row)
    }

    fn colors() -> Option<FileColors> {
        Some(FileColors::new(None, PathBuf::from("/")))
    }

    /// The file each loaded cell names, by row and column.
    fn targets(files: &[Vec<Option<FileRef>>]) -> Vec<Vec<Option<&str>>> {
        files
            .iter()
            .map(|row| {
                row.iter()
                    .map(|f| f.as_ref().map(FileRef::target))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn permute_moves_items_into_the_order() {
        let items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(permute(items, &[2, 0, 1]), ["c", "a", "b"]);
    }

    #[test]
    fn a_table_finds_files_in_the_columns_metadata_marks() {
        let rows = [file_row("a.rs", None), file_row("b.rs", None)];
        let config = Config::default();
        let mut table = RowsDelegate::new(false, None, colors(), Arc::default());
        let marked = ["name".to_string()];
        let load = |table: &mut RowsDelegate, path_columns: &[String]| {
            table.load(Rows::new(&rows, &[1, 0], path_columns), None, &config, 15.0);
        };

        load(&mut table, &marked);
        assert_eq!(
            targets(&table.files),
            [[Some("b.rs"), None], [Some("a.rs"), None]]
        );
        load(&mut table, &[]);
        assert!(table.files.is_empty(), "no metadata and no type column");
    }

    #[test]
    fn a_table_without_ls_colors_looks_for_no_files() {
        let rows = [file_row("a.rs", Some("file"))];
        let mut table = RowsDelegate::new(false, None, None, Arc::default());
        let marked = ["name".to_string()];
        table.load(
            Rows::new(&rows, &[0], &marked),
            None,
            &Config::default(),
            15.0,
        );
        assert!(table.files.is_empty());
        assert_eq!(table.cells, [["a.rs", "file", "1"]]);
    }

    #[test]
    fn rows_past_the_end_are_skipped_in_step() {
        let rows = [file_row("a.rs", Some("file"))];
        let config = Config::default();
        let shown = Rows::new(&rows, &[5, 0], &[]);

        let mut table = RowsDelegate::new(false, None, colors(), Arc::default());
        table.load(shown, None, &config, 15.0);
        assert_eq!(table.source, [0]);
        assert_eq!(table.cells.len(), 1);
        assert_eq!(targets(&table.files), [[Some("a.rs"), None, None]]);

        let mut list = ItemsDelegate::new(false, None, colors());
        list.load(shown, None, &config);
        assert_eq!(list.items, ["a.rs"]);
        assert_eq!(list.source, [0]);
        let files: Vec<Option<&str>> = list
            .files
            .iter()
            .map(|f| f.as_ref().map(FileRef::target))
            .collect();
        assert_eq!(files, [Some("a.rs")]);

        let mut plain = ItemsDelegate::new(false, None, None);
        plain.load(shown, Some("type"), &config);
        assert_eq!(plain.items, ["file"]);
        assert!(plain.files.is_empty(), "no LS_COLORS, no lookups");
    }
}
