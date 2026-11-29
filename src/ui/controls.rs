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

use crate::model::ls_colors::{FileColors, FileRef, NameStyles};
use crate::model::text;
use crate::model::type_colors::TypeColors;
use crate::ui::style;

/// Toggle a check box: the row's index in the full data and its new state.
pub type OnCheck = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;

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
            multi,
            checked: BTreeSet::new(),
            on_check,
        }
    }

    /// Load the visible rows. `wanted` limits and orders the columns.
    pub fn load(
        &mut self,
        rows: &[Value],
        visible: &[usize],
        wanted: Option<&[String]>,
        config: &Config,
        font_size: f32,
    ) {
        let all = text::columns_of(rows);
        self.columns = match wanted {
            Some(cols) => cols.to_vec(),
            None => all,
        };
        let nothing = Value::nothing(nu_protocol::Span::unknown());
        self.raw = visible
            .iter()
            .filter_map(|i| rows.get(*i))
            .map(|row| {
                self.columns
                    .iter()
                    .map(|c| {
                        text::cell(row, c)
                            .cloned()
                            .unwrap_or_else(|| nothing.clone())
                    })
                    .collect()
            })
            .collect();
        self.cells = self
            .raw
            .iter()
            .map(|row| row.iter().map(|v| text::cell_text(v, config)).collect())
            .collect();
        self.source = visible.to_vec();
        self.original = (0..self.source.len()).collect();
        self.files = self.load_files(rows, visible);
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
    /// the first of them.
    fn load_files(&self, rows: &[Value], visible: &[usize]) -> Vec<Vec<Option<FileRef>>> {
        let Some(colors) = self.names.as_ref().map(NameStyles::colors) else {
            return Vec::new();
        };
        let Some(first) = visible.first().and_then(|i| rows.get(*i)) else {
            return Vec::new();
        };
        let paths: Vec<bool> = self
            .columns
            .iter()
            .map(|c| colors.is_path_column(c, first))
            .collect();
        if !paths.contains(&true) {
            return Vec::new();
        }
        visible
            .iter()
            .filter_map(|i| rows.get(*i))
            .map(|row| {
                self.columns
                    .iter()
                    .zip(&paths)
                    .map(|(column, is_path)| {
                        is_path.then(|| colors.file_ref(column, row)).flatten()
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
            (Some(names), Some(file)) => names.style(&file.target, file.kind.as_deref()),
            _ => value.and_then(|v| self.types.style(v)),
        };
        div()
            .w_full()
            .truncate()
            .when(self.numeric.get(c).copied().unwrap_or(false), |d| {
                d.text_right()
            })
            .child(style::styled_from(text, 0, cell_style, cx.theme()))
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
        div()
            .w_full()
            .child(style::styled_from(name, 0, header, cx.theme()))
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
    /// The file each item shows, drawn in its `LS_COLORS`.
    pub files: Vec<Option<FileRef>>,
    names: Option<NameStyles>,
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
            source: Vec::new(),
            selected: None,
            multi,
            checked: BTreeSet::new(),
            on_check,
        }
    }

    /// The file `item` shows, given the column it shows.
    pub fn file_of(&self, item: &Value, display: Option<&str>) -> Option<FileRef> {
        self.names.as_ref()?.colors().item_file(item, display)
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
            (Some(names), Some(file)) => names.style(&file.target, file.kind.as_deref()),
            _ => None,
        };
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
                .child(row.child(style::styled_from(text, 0, name_style, cx.theme()))),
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
    use super::permute;

    #[test]
    fn permute_moves_items_into_the_order() {
        let items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(permute(items, &[2, 0, 1]), ["c", "a", "b"]);
    }
}
