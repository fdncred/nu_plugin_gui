//! GPUI delegates for the data widgets: rows for `gui table`, items for
//! `gui list`. Both hold display text for the visible rows plus each row's
//! index in the widget's full data, which is what the session works in.
//! File names in them are drawn in their `LS_COLORS`, looked up the first
//! time a row is drawn; a table's other cells and its headers take
//! `color_config`'s colors, as `table` draws them.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::component::checkbox::Checkbox;
use gpui::component::list::{ListDelegate, ListItem, ListState};
use gpui::component::searchable_list::SearchableListItem;
use gpui::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui::component::{ActiveTheme as _, IndexPath, h_flex};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Bounds, Context, Div, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use nu_protocol::{Config, Value};

use crate::model::ansi;
use crate::model::ls_colors::{self, FileColors, FileRef, NameStyles};
use crate::model::paint::Spans;
use crate::model::session::Sort;
use crate::model::text;
use crate::model::type_colors::TypeColors;
use crate::ui::style::{self, Backdrop, Surface};

/// Toggle a check box: the row's index in the full data and its new state.
pub type OnCheck = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;

/// Sort a table by a column, or put it back in data order (`None`).
pub type OnSort = Rc<dyn Fn(Option<Sort>, &mut Window, &mut App)>;

/// One item of a `gui select` dropdown. Its value is its index in the
/// widget's data, so two items that show the same text stay apart.
#[derive(Debug, Clone)]
pub struct Choice {
    index: usize,
    title: SharedString,
}

impl Choice {
    /// The dropdown items for the texts of a select's data, in order.
    pub fn all(texts: Vec<String>) -> Vec<Self> {
        texts
            .into_iter()
            .enumerate()
            .map(|(index, text)| Self {
                index,
                title: text.into(),
            })
            .collect()
    }
}

impl SearchableListItem for Choice {
    type Value = usize;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &usize {
        &self.index
    }
}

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

/// The rows, cells, items and menu entries drawn in a frame while the
/// inspector is open: the widget's id, what the part is, and where it was
/// drawn, cut to what shows.
pub type Parts = Vec<(String, String, Bounds<Pixels>)>;

/// Tells the inspector where a widget's rows, cells or items were drawn.
#[derive(Clone)]
pub struct PartRecorder {
    id: String,
    frame: Rc<RefCell<Parts>>,
}

impl PartRecorder {
    /// A recorder for widget `id`'s parts, into the inspector's `frame`.
    pub fn new(id: &str, frame: Rc<RefCell<Parts>>) -> Self {
        Self {
            id: id.to_string(),
            frame,
        }
    }

    /// Whether it records into `frame`.
    pub fn records_into(&self, frame: &Rc<RefCell<Parts>>) -> bool {
        Rc::ptr_eq(&self.frame, frame)
    }
}

/// `wrapper` around one part of a widget: it reports where its only child
/// was drawn as `part` when `recorder` is given. The wrapper is drawn
/// either way, so opening the inspector moves nothing.
pub fn part(wrapper: Div, recorder: Option<&PartRecorder>, part: impl FnOnce() -> String) -> Div {
    let Some(recorder) = recorder else {
        return wrapper;
    };
    let frame = recorder.frame.clone();
    let id = recorder.id.clone();
    let part = part();
    on_drawn(wrapper, move |shown| {
        frame.borrow_mut().push((id.clone(), part.clone(), shown));
    })
}

/// `wrapper`, calling `report` with where its only child was drawn, cut to
/// what shows. A child scrolled out of its parent still has bounds there,
/// so one that doesn't show at all isn't reported.
pub fn on_drawn(wrapper: Div, report: impl Fn(Bounds<Pixels>) + 'static) -> Div {
    wrapper.on_children_prepainted(move |children, window, _| {
        let Some(bounds) = children.first() else {
            return;
        };
        let shown = bounds.intersect(&window.content_mask().bounds);
        if shown.size.width > px(0.) && shown.size.height > px(0.) {
            report(shown);
        }
    })
}

/// A cell's text as the inspector names it: cut to `PART_TEXT` characters.
fn part_text(text: &str) -> String {
    const PART_TEXT: usize = 40;
    match text.char_indices().nth(PART_TEXT) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_string(),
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
    /// The column the session sorted the rows by, for the header's arrows.
    sort: Option<Sort>,
    /// Display text per visible row and column, without ANSI escapes.
    cells: Vec<Vec<String>>,
    /// The colors each cell's ANSI escapes ask for, by visible row and
    /// column. Empty when no cell has escapes.
    painted: Vec<Vec<Spans>>,
    /// The cell values, for sorting by value instead of by text.
    raw: Vec<Vec<Value>>,
    /// Each visible row's index in the full data.
    pub source: Vec<usize>,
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
    pub on_sort: Option<OnSort>,
    /// Set while the inspector is open, to tell it where cells are drawn.
    pub parts: Option<PartRecorder>,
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
            painted: Vec::new(),
            raw: Vec::new(),
            source: Vec::new(),
            numeric: Vec::new(),
            files: Vec::new(),
            names: colors.map(NameStyles::new),
            types,
            backdrop: None,
            multi,
            checked: BTreeSet::new(),
            on_check,
            on_sort: None,
            parts: None,
        }
    }

    /// Load the visible rows, in the order they show: the session sorts
    /// them (see [`RowsDelegate::set_sort`]).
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
        self.painted.clear();
        let width = self.columns.len();
        let height = self.raw.len();
        let painted = &mut self.painted;
        self.cells = self
            .raw
            .iter()
            .enumerate()
            .map(|(r, row)| {
                row.iter()
                    .enumerate()
                    .map(|(c, v)| {
                        let text = text::cell_text(v, config);
                        let Some(colored) = ansi::parse(&text) else {
                            return text;
                        };
                        let (text, spans) = colored.into_parts();
                        if painted.is_empty() {
                            *painted = vec![vec![Spans::new(); width]; height];
                        }
                        painted[r][c] = spans;
                        text
                    })
                    .collect()
            })
            .collect();
        self.source = source;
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
    }

    /// Show the arrows of the column the session sorted the rows by.
    pub fn set_sort(&mut self, sort: Option<Sort>) {
        self.sort = sort;
    }

    /// Ask the session to sort by column `name` as `sort` says.
    fn request_sort(&self, name: &str, sort: ColumnSort, window: &mut Window, cx: &mut App) {
        let Some(on_sort) = self.on_sort.clone() else {
            return;
        };
        let sort = match sort {
            ColumnSort::Default => None,
            ColumnSort::Ascending | ColumnSort::Descending => Some(Sort {
                column: name.to_string(),
                descending: sort == ColumnSort::Descending,
            }),
        };
        // The table is being updated when it asks; the session's answer
        // updates it again, so that waits until this update is over.
        window.defer(cx, move |window, cx| on_sort(sort, window, cx));
    }

    /// How column `name` is sorted, as the header arrows show it.
    fn column_sort(&self, name: &str) -> ColumnSort {
        match &self.sort {
            Some(sort) if sort.column == name && sort.descending => ColumnSort::Descending,
            Some(sort) if sort.column == name => ColumnSort::Ascending,
            _ => ColumnSort::Default,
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
        let sort = self.column_sort(&name);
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
        let source = self.source.get(row_ix).copied().unwrap_or(0);
        if self.multi && col_ix == 0 {
            let on_check = self.on_check.clone();
            return part(div().w_full(), self.parts.as_ref(), || {
                format!("row {source} (position {row_ix}), its check box")
            })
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
        // Only the inspector names cells.
        let label = self.parts.as_ref().map(|_| part_text(&text));
        let theme = cx.theme();
        let backdrop = Backdrop::cached(&mut self.backdrop, Surface::TableRow, theme);
        let drawn = match self.painted.get(row_ix).and_then(|r| r.get(c)) {
            Some(spans) if !spans.is_empty() => {
                style::painted(text, spans, cell_style, theme, &backdrop)
            }
            _ => style::styled_from(text, 0, cell_style, theme, &backdrop),
        };
        let name = self.columns.get(c).map_or("", String::as_str);
        part(div().w_full(), self.parts.as_ref(), || {
            format!(
                "row {source} (position {row_ix}), column {name}: {}",
                label.unwrap_or_default()
            )
        })
        .child(
            div()
                .w_full()
                .truncate()
                .when(self.numeric.get(c).copied().unwrap_or(false), |d| {
                    d.text_right()
                })
                .child(drawn),
        )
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
        // Clicking the name sorts too, in the order the arrows go: down,
        // up, then back to data order.
        let next = match self.column_sort(&name) {
            ColumnSort::Default => ColumnSort::Descending,
            ColumnSort::Descending => ColumnSort::Ascending,
            ColumnSort::Ascending => ColumnSort::Default,
        };
        let sortable = !(self.multi && col_ix == 0) && self.on_sort.is_some();
        let on_sort = self.on_sort.clone();
        div()
            .id(("th", col_ix))
            .w_full()
            .when(sortable, |d| d.cursor_pointer())
            .child(style::styled_from(
                name.clone(),
                0,
                header,
                theme,
                &backdrop,
            ))
            .when_some(on_sort.filter(|_| sortable), move |d, on_sort| {
                d.on_click(move |_, window, cx| {
                    let sort = match next {
                        ColumnSort::Default => None,
                        ColumnSort::Ascending | ColumnSort::Descending => Some(Sort {
                            column: name.clone(),
                            descending: next == ColumnSort::Descending,
                        }),
                    };
                    on_sort(sort, window, cx);
                })
            })
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        if self.multi && col_ix == 0 {
            return;
        }
        if let Some(name) = self.columns.get(col_ix - self.offset()) {
            self.request_sort(name, sort, window, cx);
        }
    }
}

/// `natural` widths after new rows: each column as wide as it was or as its
/// new content, whichever is wider. A column count that changed starts over.
fn grown_widths(old: &[f32], measured: Vec<f32>) -> Vec<f32> {
    if old.len() != measured.len() {
        return measured;
    }
    old.iter().zip(measured).map(|(a, b)| a.max(b)).collect()
}

/// The narrowest a column gets when a table shrinks to fit its pane.
const SHRINK_FLOOR: f32 = 120.0;

/// Column widths that fill `room`. Extra width is shared in proportion to
/// each column's own, so a wide column grows most. When the columns are
/// too wide, the widest are cut to one width so they fit, their text
/// ending in an ellipsis, and none goes below [`SHRINK_FLOOR`]; past that
/// the table scrolls sideways.
fn fill_widths(natural: &[f32], room: f32) -> Vec<f32> {
    let total: f32 = natural.iter().sum();
    if total <= 0.0 || room <= 0.0 {
        return natural.to_vec();
    }
    if room >= total {
        let scale = room / total;
        return natural.iter().map(|w| (w * scale).floor()).collect();
    }
    let cap = shrink_cap(natural, total, room).max(SHRINK_FLOOR);
    natural.iter().map(|w| w.min(cap).floor()).collect()
}

/// The width that, with every column wider than it cut to it, makes the
/// columns `room` wide in all.
fn shrink_cap(natural: &[f32], total: f32, room: f32) -> f32 {
    let mut widest = natural.to_vec();
    widest.sort_by(|a, b| b.total_cmp(a));
    // With the `cut` widest columns at `cap`, the rest keep `rest`.
    let mut rest = total;
    for (i, w) in widest.iter().enumerate() {
        rest -= w;
        let cut = (i + 1) as f32;
        let cap = (room - rest) / cut;
        if cap >= widest.get(i + 1).copied().unwrap_or(0.0) {
            return cap;
        }
    }
    0.0
}

/// Items of a `gui list`.
pub struct ItemsDelegate {
    pub items: Vec<String>,
    /// The value each item shows, for its `color_config` color when it
    /// names no file.
    values: Vec<Value>,
    types: Arc<TypeColors>,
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
    /// Set while the inspector is open, to tell it where items are drawn.
    pub parts: Option<PartRecorder>,
}

impl ItemsDelegate {
    /// `colors` is `None` when file names are drawn plain.
    pub fn new(
        multi: bool,
        on_check: Option<OnCheck>,
        colors: Option<FileColors>,
        types: Arc<TypeColors>,
    ) -> Self {
        Self {
            items: Vec::new(),
            values: Vec::new(),
            types,
            files: Vec::new(),
            names: colors.map(NameStyles::new),
            backdrop: None,
            source: Vec::new(),
            selected: None,
            multi,
            checked: BTreeSet::new(),
            on_check,
            parts: None,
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
        let nothing = Value::nothing(nu_protocol::Span::unknown());
        self.items = Vec::with_capacity(count);
        self.values = Vec::with_capacity(count);
        self.source = Vec::with_capacity(count);
        self.files = Vec::with_capacity(if colored { count } else { 0 });
        for (i, item) in rows.shown() {
            let shown = text::item_value(item, display).unwrap_or(&nothing);
            self.items.push(text::cell_text(shown, config));
            self.values.push(shown.clone());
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
        let item_style = match (&mut self.names, file) {
            (Some(names), Some(file)) => names.style(file.target(), file.kind()),
            _ => self.values.get(ix.row).and_then(|v| self.types.style(v)),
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
        let wrapper = part(div().w_full(), self.parts.as_ref(), || {
            format!("item {source} (position {}): {}", ix.row, part_text(&text))
        });
        Some(ListItem::new(ix).selected(self.selected == Some(ix)).child(
            wrapper.child(row.child(style::styled_from(text, 0, item_style, theme, &backdrop))),
        ))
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

    use super::{
        ItemsDelegate, Rows, RowsDelegate, TABLE_CHROME, fill_widths, grown_widths, part_text,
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
    fn the_inspector_names_long_cells_by_their_start() {
        assert_eq!(part_text("short"), "short");
        let long = "é".repeat(45);
        assert_eq!(part_text(&long), format!("{}…", "é".repeat(40)));
    }

    #[test]
    fn a_cells_escapes_color_it_and_leave_its_text() {
        let rows = [Value::test_record(nu_protocol::record! {
            "op" => Value::test_string("call"),
            "args" => Value::test_string("\x1b[96mdecl 3\x1b[0m"),
        })];
        let mut table = RowsDelegate::new(false, None, None, Arc::default());
        table.load(Rows::new(&rows, &[0], &[]), None, &Config::default(), 15.0);
        assert_eq!(table.cells, [["call", "decl 3"]]);
        assert!(table.painted[0][0].is_empty());
        assert_eq!(table.painted[0][1].len(), 1);
        assert_eq!(table.painted[0][1][0].0, 0..6);

        let plain = [Value::test_record(nu_protocol::record! {
            "op" => Value::test_string("call"),
        })];
        table.load(Rows::new(&plain, &[0], &[]), None, &Config::default(), 15.0);
        assert!(table.painted.is_empty(), "nothing to paint");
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

        let mut list = ItemsDelegate::new(false, None, colors(), Arc::default());
        list.load(shown, None, &config);
        assert_eq!(list.items, ["a.rs"]);
        assert_eq!(list.source, [0]);
        let files: Vec<Option<&str>> = list
            .files
            .iter()
            .map(|f| f.as_ref().map(FileRef::target))
            .collect();
        assert_eq!(files, [Some("a.rs")]);

        let mut plain = ItemsDelegate::new(false, None, None, Arc::default());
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
            "narrow columns aren't cut"
        );
        assert_eq!(
            fill_widths(&[56.0, 168.0, 420.0, 206.0], 640.0),
            [56.0, 168.0, 210.0, 206.0],
            "the widest is cut to fit"
        );
        assert_eq!(
            fill_widths(&[400.0, 300.0, 50.0], 450.0),
            [200.0, 200.0, 50.0],
            "two wide ones share the cut"
        );
        assert_eq!(
            fill_widths(&[400.0, 300.0, 50.0], 200.0),
            [120.0, 120.0, 50.0],
            "never below the floor"
        );
        assert_eq!(fill_widths(&[400.0], -10.0), [400.0], "not measured yet");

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
