//! GPUI delegates for the data widgets: rows for `gui table`, items for
//! `gui list`. Both hold display text for the visible rows plus each row's
//! index in the widget's full data, which is what the session works in.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::component::checkbox::Checkbox;
use gpui::component::list::{ListDelegate, ListItem, ListState};
use gpui::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui::component::{IndexPath, h_flex};
use gpui::prelude::FluentBuilder as _;
use gpui::{App, Context, IntoElement, ParentElement, Styled, Window, div, px};
use nu_protocol::{Config, Value};

use crate::model::text;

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
    pub multi: bool,
    pub checked: BTreeSet<usize>,
    pub on_check: Option<OnCheck>,
}

impl RowsDelegate {
    pub fn new(multi: bool, on_check: Option<OnCheck>) -> Self {
        Self {
            columns: Vec::new(),
            widths: Vec::new(),
            cells: Vec::new(),
            raw: Vec::new(),
            source: Vec::new(),
            original: Vec::new(),
            numeric: Vec::new(),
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
        _cx: &mut Context<TableState<Self>>,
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
        div()
            .w_full()
            .truncate()
            .when(self.numeric.get(c).copied().unwrap_or(false), |d| {
                d.text_right()
            })
            .child(text)
            .into_any_element()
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
        self.cells = order.iter().map(|i| self.cells[*i].clone()).collect();
        self.raw = order.iter().map(|i| self.raw[*i].clone()).collect();
        self.source = order.iter().map(|i| self.source[*i]).collect();
        self.original = order.iter().map(|i| self.original[*i]).collect();
    }
}

/// Items of a `gui list`.
pub struct ItemsDelegate {
    pub items: Vec<String>,
    pub source: Vec<usize>,
    pub selected: Option<IndexPath>,
    pub multi: bool,
    pub checked: BTreeSet<usize>,
    pub on_check: Option<OnCheck>,
}

impl ItemsDelegate {
    pub fn new(multi: bool, on_check: Option<OnCheck>) -> Self {
        Self {
            items: Vec::new(),
            source: Vec::new(),
            selected: None,
            multi,
            checked: BTreeSet::new(),
            on_check,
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
        _cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let text = self.items.get(ix.row)?.clone();
        let source = self.source.get(ix.row).copied()?;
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
                .child(row.child(text)),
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
