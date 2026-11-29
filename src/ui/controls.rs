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

/// The width of the check box column a `--multi` table starts with.
const CHECK_COLUMN_WIDTH: f32 = 36.0;

/// What a table's border and vertical scrollbar take from the width its
/// columns can fill, so filling never makes it scroll sideways.
const TABLE_CHROME: f32 = 16.0;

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
    /// Each column's width for its content, or the width the user dragged
    /// it to. See [`RowsDelegate::load`] for how it follows new rows.
    natural: Vec<f32>,
    /// The user sized the columns, so they keep their widths.
    sized_by_user: bool,
    /// The font size `natural` was measured at.
    font_size: f32,
    /// The width the table has for its columns, once it has been measured.
    room: f32,
    /// The widths the columns are drawn at: `natural` spread across `room`.
    widths: Vec<f32>,
    /// The column the rows are sorted by, by name, so the sort stays when
    /// new rows arrive.
    sort: Option<(String, ColumnSort)>,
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
            natural: Vec::new(),
            sized_by_user: false,
            font_size: 0.0,
            room: 0.0,
            widths: Vec::new(),
            sort: None,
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

    /// Load the visible rows, in the order the table is sorted by.
    ///
    /// Column widths follow the content without jumping: they are measured
    /// afresh when the columns or the font size change, and otherwise only
    /// grow, so typing in a search or a `--refresh` tick doesn't shift them.
    /// Widths the user dragged stay until the columns change.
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
        let columns = match wanted {
            Some(cols) => cols.to_vec(),
            None => text::columns_of(rows.all),
        };
        let same_columns = columns == self.columns;
        self.columns = columns;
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
        let measured: Vec<f32> = self
            .columns
            .iter()
            .enumerate()
            .map(|(c, name)| {
                let cells: Vec<&str> = self.cells.iter().map(|r| r[c].as_str()).collect();
                style::column_width(name, &cells, font_size)
            })
            .collect();
        if !same_columns {
            self.sized_by_user = false;
        }
        if !self.sized_by_user {
            self.natural = if same_columns && font_size == self.font_size {
                grown_widths(&self.natural, measured)
            } else {
                measured
            };
        }
        self.font_size = font_size;
        self.widths = self.layout();
        self.sort = self
            .sort
            .take()
            .filter(|(name, _)| self.columns.contains(name));
        if let Some((name, sort)) = self.sort.clone() {
            self.sort_by(&name, sort);
        }
    }

    /// The widths to draw the columns at.
    fn layout(&self) -> Vec<f32> {
        if self.sized_by_user {
            return self.natural.clone();
        }
        let check = if self.multi { CHECK_COLUMN_WIDTH } else { 0.0 };
        fill_widths(&self.natural, self.room - check - TABLE_CHROME)
    }

    /// The width the table was last measured at; 0 before the first time.
    pub fn room(&self) -> f32 {
        self.room
    }

    /// Spread the columns across a table `width` wide.
    ///
    /// # Returns
    ///
    /// Whether the column widths changed, so the table must take them.
    pub fn fit_to(&mut self, width: f32) -> bool {
        self.room = width;
        let widths = self.layout();
        let changed = widths != self.widths;
        self.widths = widths;
        changed
    }

    /// Keep the widths the user dragged the columns to, the check box
    /// column's included when the table has one.
    pub fn set_user_widths(&mut self, widths: &[f32]) {
        let data = widths.get(self.offset()..).unwrap_or_default();
        if data.len() != self.columns.len() {
            return;
        }
        self.natural = data.to_vec();
        self.widths = data.to_vec();
        self.sized_by_user = true;
    }

    /// Sort the loaded rows by the column `name`, and remember the sort for
    /// rows that arrive later. `ColumnSort::Default` puts them back in the
    /// order they arrived and forgets it.
    pub fn sort_by(&mut self, name: &str, sort: ColumnSort) {
        let Some(c) = self.columns.iter().position(|col| col == name) else {
            return;
        };
        let order = sort_order(&self.raw, c, sort, &self.original);
        self.cells = permute(std::mem::take(&mut self.cells), &order);
        self.raw = permute(std::mem::take(&mut self.raw), &order);
        if !self.files.is_empty() {
            self.files = permute(std::mem::take(&mut self.files), &order);
        }
        self.source = order.iter().map(|i| self.source[*i]).collect();
        self.original = order.iter().map(|i| self.original[*i]).collect();
        self.sort = (sort != ColumnSort::Default).then(|| (name.to_string(), sort));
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
            return Column::new("__check", "")
                .width(px(CHECK_COLUMN_WIDTH))
                .resizable(false);
        }
        let c = col_ix - self.offset();
        let name = self.columns.get(c).cloned().unwrap_or_default();
        let sort = match &self.sort {
            Some((sorted, sort)) if *sorted == name => *sort,
            _ => ColumnSort::Default,
        };
        let col = Column::new(name.clone(), name)
            .width(px(self.widths.get(c).copied().unwrap_or(100.)))
            .sort(sort);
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
        if let Some(name) = self.columns.get(col_ix - self.offset()).cloned() {
            self.sort_by(&name, sort);
        }
    }
}

/// The order of `raw`'s rows sorted by column `column`: by value up or
/// down, or back to the order they arrived in, which `original` holds.
/// Equal values keep their order.
///
/// # Returns
///
/// `order[i]` is the index of the row that goes at `i`.
fn sort_order(
    raw: &[Vec<Value>],
    column: usize,
    sort: ColumnSort,
    original: &[usize],
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..raw.len()).collect();
    let cell = |row: usize| raw.get(row).and_then(|r| r.get(column));
    match sort {
        ColumnSort::Default => order.sort_by_key(|i| original.get(*i).copied().unwrap_or(*i)),
        ColumnSort::Ascending | ColumnSort::Descending => order.sort_by(|a, b| {
            let ord = cell(*a)
                .partial_cmp(&cell(*b))
                .unwrap_or(std::cmp::Ordering::Equal);
            if sort == ColumnSort::Descending {
                ord.reverse()
            } else {
                ord
            }
        }),
    }
    order
}

/// `natural` widths after new rows: each column as wide as it was or as its
/// new content, whichever is wider. A column count that changed starts over.
fn grown_widths(old: &[f32], measured: Vec<f32>) -> Vec<f32> {
    if old.len() != measured.len() {
        return measured;
    }
    old.iter().zip(measured).map(|(a, b)| a.max(b)).collect()
}

/// Column widths that fill `room`: the extra width shared in proportion to
/// each column's own, so a wide column grows most. Columns that already
/// fill it keep their widths, and the table scrolls sideways.
fn fill_widths(natural: &[f32], room: f32) -> Vec<f32> {
    let total: f32 = natural.iter().sum();
    if total <= 0.0 || room <= total {
        return natural.to_vec();
    }
    let scale = room / total;
    natural.iter().map(|w| (w * scale).floor()).collect()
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

    use gpui::component::table::ColumnSort;

    use super::{
        ItemsDelegate, Rows, RowsDelegate, TABLE_CHROME, fill_widths, grown_widths, permute,
        sort_order,
    };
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

    fn sized(n: i64) -> Value {
        let mut row = Record::new();
        row.push("n", Value::test_int(n));
        row.push("text", Value::test_string("x".repeat(n as usize)));
        Value::test_record(row)
    }

    #[test]
    fn rows_sort_by_value_and_back_to_arrival() {
        let raw = vec![
            vec![Value::test_int(2)],
            vec![Value::test_int(3)],
            vec![Value::test_int(1)],
        ];
        let arrival = [0, 1, 2];
        assert_eq!(
            sort_order(&raw, 0, ColumnSort::Ascending, &arrival),
            [2, 0, 1]
        );
        assert_eq!(
            sort_order(&raw, 0, ColumnSort::Descending, &arrival),
            [1, 0, 2]
        );
        assert_eq!(
            sort_order(&raw, 0, ColumnSort::Default, &[2, 0, 1]),
            [1, 2, 0]
        );
    }

    #[test]
    fn a_sort_stays_when_new_rows_arrive() {
        let config = Config::default();
        let mut table = RowsDelegate::new(false, None, None, Arc::default());
        let first = [sized(1), sized(3), sized(2)];
        table.load(Rows::new(&first, &[0, 1, 2], &[]), None, &config, 15.0);
        table.sort_by("n", ColumnSort::Descending);
        assert_eq!(table.source, [1, 2, 0]);

        let next = [sized(5), sized(4), sized(6)];
        table.load(Rows::new(&next, &[0, 1, 2], &[]), None, &config, 15.0);
        assert_eq!(table.source, [2, 0, 1], "still biggest first");
        table.sort_by("n", ColumnSort::Default);
        assert_eq!(table.source, [0, 1, 2]);
        table.load(Rows::new(&next, &[0, 1, 2], &[]), None, &config, 15.0);
        assert_eq!(table.source, [0, 1, 2], "the default sort is forgotten");
    }

    #[test]
    fn widths_grow_with_content_but_never_shrink_on_reload() {
        assert_eq!(
            grown_widths(&[100.0, 50.0], vec![80.0, 70.0]),
            [100.0, 70.0]
        );
        assert_eq!(grown_widths(&[100.0], vec![80.0, 70.0]), [80.0, 70.0]);

        let config = Config::default();
        let mut table = RowsDelegate::new(false, None, None, Arc::default());
        let wide = [sized(40)];
        let narrow = [sized(1)];
        table.load(Rows::new(&wide, &[0], &[]), None, &config, 15.0);
        let measured = table.natural.clone();
        table.load(Rows::new(&narrow, &[0], &[]), None, &config, 15.0);
        assert_eq!(
            table.natural, measured,
            "a search that hides rows keeps widths"
        );
        table.load(Rows::new(&narrow, &[0], &[]), None, &config, 20.0);
        assert!(
            table.natural[1] < measured[1],
            "a new font size measures again"
        );
    }

    #[test]
    fn columns_fill_the_table_unless_the_user_sized_them() {
        assert_eq!(fill_widths(&[100.0, 50.0], 300.0), [200.0, 100.0]);
        assert_eq!(
            fill_widths(&[100.0, 50.0], 120.0),
            [100.0, 50.0],
            "too narrow"
        );

        let config = Config::default();
        let mut table = RowsDelegate::new(true, None, None, Arc::default());
        let rows = [sized(1)];
        table.load(Rows::new(&rows, &[0], &[]), None, &config, 15.0);
        let natural: f32 = table.natural.iter().sum();
        let room = natural * 2.0 + 36.0 + TABLE_CHROME;
        assert!(table.fit_to(room));
        let filled: f32 = table.widths.iter().sum();
        assert!((filled - natural * 2.0).abs() <= table.widths.len() as f32);
        assert!(!table.fit_to(room), "the same width changes nothing");

        // The check box column comes first in what the table reports.
        table.set_user_widths(&[36.0, 90.0, 40.0]);
        assert_eq!(table.widths, [90.0, 40.0]);
        assert!(!table.fit_to(room * 2.0), "dragged widths stay");
        table.load(Rows::new(&rows, &[0], &[]), None, &config, 15.0);
        assert_eq!(table.widths, [90.0, 40.0], "and survive new rows");
    }
}
