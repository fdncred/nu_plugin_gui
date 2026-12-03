//! What the inspector shows about the widget under the pointer, and the log
//! of what happened in a window. No GPUI types: the view adds what only it
//! knows (bounds, the pointer, the control drawing the widget).

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use nu_protocol::{Config, Value};

use super::hooks::Outcome;
use super::session::{DataSource, Event, Session};
use super::size::Size;
use super::text;
use super::widget::{Kind, LabelPlacement, MenuItem, Widget};

/// Characters of a value the inspector shows before cutting it short.
const MAX_TEXT: usize = 160;

/// Entries the log keeps; the oldest drop off first.
pub const LOG_CAPACITY: usize = 200;

/// What the inspector shows instead of a `--password` textbox's text.
const HIDDEN: &str = "(hidden)";

/// One line of the inspector: what is known, and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub name: &'static str,
    pub value: String,
}

impl Fact {
    /// A fact named `name`.
    pub fn new(name: &'static str, value: impl Into<String>) -> Self {
        Self {
            name,
            value: value.into(),
        }
    }
}

/// Everything the session knows about one widget: its builder's options,
/// where its content comes from, what it shows, its value, its selection,
/// who follows it and which hooks it has.
///
/// # Arguments
///
/// * `session` - the window's session
/// * `id` - the widget to describe
///
/// # Returns
///
/// The facts in reading order; empty for an unknown id.
pub fn widget_facts(session: &Session, id: &str) -> Vec<Fact> {
    let Some(w) = session.widget(id) else {
        return Vec::new();
    };
    let config = &session.config;
    let mut facts = vec![
        Fact::new(
            "id",
            if w.auto_id {
                format!("{id} (generated; set one with --id)")
            } else {
                id.to_string()
            },
        ),
        Fact::new("command", format!("gui {}", w.kind.type_name())),
        Fact::new("inside", path_text(session.ancestors_of(id))),
    ];
    if !w.children.is_empty() {
        let ids: Vec<&str> = w.children.iter().map(|c| c.id.as_str()).collect();
        facts.push(Fact::new("children", ids.join(", ")));
    }
    facts.extend(options(&w.kind));
    if let Some(color) = w.color {
        facts.push(Fact::new("--color", color.name()));
    }
    facts.push(Fact::new("size", layout_text(w)));
    if let Some(source) = session.data_source(id) {
        facts.push(Fact::new("data", source_text(&source)));
    }
    if w.source.is_some() {
        facts.push(Fact::new("closure", "turns its input into what it shows"));
    }
    if let Some(resolved) = session.resolved(id) {
        if resolved.pending {
            facts.push(Fact::new("loading", "its closure is running"));
        }
        if let Some(err) = &resolved.error {
            facts.push(Fact::new("error", err.clone()));
        }
    }
    if let Some(shows) = shows_text(session, w) {
        facts.push(Fact::new("shows", shows));
    }
    if let Some(value) = session.state_value(id) {
        let text = if is_password(w) {
            HIDDEN.to_string()
        } else {
            brief(&value, config)
        };
        facts.push(Fact::new("value", text));
    }
    if w.kind.is_selectable() {
        facts.push(Fact::new("selection", selection_text(session, id)));
    }
    let followers = session.dependents(id);
    if !followers.is_empty() {
        facts.push(Fact::new("followed by", followers.join(", ")));
    }
    facts.push(Fact::new("hooks", hooks_text(w)));
    facts.push(Fact::new("state", state_text(session, w)));
    facts.push(Fact::new(
        "revisions",
        format!(
            "content {}, value {}",
            session.revision(id),
            session.value_revision(id)
        ),
    ));
    facts
}

/// The containers a widget is in, outermost first.
fn path_text(ancestors: &[String]) -> String {
    if ancestors.is_empty() {
        "the window".into()
    } else {
        ancestors.join(" > ")
    }
}

/// The builder's own options, named by their flags.
fn options(kind: &Kind) -> Vec<Fact> {
    let yes = |on: bool| if on { "yes" } else { "no" };
    let or_none = |text: &Option<String>| text.clone().unwrap_or_else(|| "none".into());
    let number = |n: Option<f64>| n.map_or_else(|| "none".into(), |n| n.to_string());
    match kind {
        Kind::Row { gap } | Kind::Column { gap, .. } => {
            let mut out = vec![Fact::new("--gap", gap_text(*gap))];
            if let Kind::Column { scroll, .. } = kind {
                out.push(Fact::new("--scroll", yes(*scroll)));
            }
            out
        }
        Kind::Split { vertical, sizes } => vec![
            Fact::new("--vertical", yes(*vertical)),
            Fact::new(
                "--sizes",
                if sizes.is_empty() {
                    "even".into()
                } else {
                    sizes.iter().map(size_text).collect::<Vec<_>>().join(", ")
                },
            ),
        ],
        Kind::Tab { title } | Kind::Box { title } => vec![Fact::new("title", title.clone())],
        Kind::Form => Vec::new(),
        Kind::Label(o) => vec![
            Fact::new("text", or_none(&o.text)),
            Fact::new("--size", format!("{:?}", o.size).to_lowercase()),
            Fact::new("--bold", yes(o.bold)),
            Fact::new("--muted", yes(o.muted)),
            Fact::new(
                "placement",
                match o.placement {
                    LabelPlacement::Inline => "in the window",
                    LabelPlacement::Titlebar => "the title bar (--titlebar)",
                    LabelPlacement::Status => "the status bar (--status)",
                },
            ),
        ],
        Kind::Markdown { text } => vec![Fact::new("text", or_none(text))],
        Kind::Image { path } => vec![Fact::new("path", or_none(path))],
        Kind::Progress {
            value,
            total,
            label,
        } => vec![
            Fact::new("--value", number(*value)),
            Fact::new("--total", number(*total)),
            Fact::new("--label", or_none(label)),
        ],
        Kind::Separator { vertical, label } => vec![
            Fact::new("--vertical", yes(*vertical)),
            Fact::new("label", or_none(label)),
        ],
        Kind::Preview {
            max_bytes,
            line_numbers,
        } => vec![
            Fact::new("--max-bytes", max_bytes.to_string()),
            Fact::new("--line-numbers", yes(*line_numbers)),
        ],
        Kind::Log { max_lines } => vec![Fact::new("--max-lines", max_lines.to_string())],
        Kind::Chart(o) => vec![
            Fact::new("--kind", format!("{:?}", o.kind).to_lowercase()),
            Fact::new("--x", or_none(&o.x)),
            Fact::new("--y", or_none(&o.y)),
            Fact::new("--title", or_none(&o.title)),
        ],
        Kind::Button { label, variant } => vec![
            Fact::new("label", label.clone()),
            Fact::new("--variant", format!("{variant:?}").to_lowercase()),
        ],
        Kind::TextBox(o) => vec![
            Fact::new("--placeholder", or_none(&o.placeholder)),
            Fact::new(
                "--value",
                if o.password {
                    HIDDEN.to_string()
                } else {
                    cut(&o.value)
                },
            ),
            Fact::new("--password", yes(o.password)),
            Fact::new(
                "--rows",
                o.rows
                    .map_or_else(|| "one line".into(), |rows| rows.to_string()),
            ),
            Fact::new("--label", or_none(&o.label)),
        ],
        Kind::Checkbox { label, checked } | Kind::Switch { label, checked } => vec![
            Fact::new("label", label.clone()),
            Fact::new("--checked", yes(*checked)),
        ],
        Kind::Radio(o) | Kind::Select(o) | Kind::List(o) => vec![
            Fact::new(
                "items",
                o.items.as_ref().map_or_else(
                    || "its data".into(),
                    |items| format!("{} given", items.len()),
                ),
            ),
            Fact::new("--display", or_none(&o.display)),
            Fact::new("--index", yes(o.index)),
            Fact::new(
                "--selected",
                o.selected.map_or_else(|| "none".into(), |i| i.to_string()),
            ),
            Fact::new("--placeholder", or_none(&o.placeholder)),
            Fact::new("--horizontal", yes(o.horizontal)),
            Fact::new("--multi", yes(o.multi)),
            Fact::new("--label", or_none(&o.label)),
        ],
        Kind::Number(o) => vec![
            Fact::new("--min", number(o.min)),
            Fact::new("--max", number(o.max)),
            Fact::new("--step", o.step.to_string()),
            Fact::new("--value", number(o.value)),
            Fact::new("whole numbers", yes(o.ints)),
            Fact::new("--placeholder", or_none(&o.placeholder)),
            Fact::new("--label", or_none(&o.label)),
        ],
        Kind::Date(o) => vec![
            Fact::new(
                "--value",
                o.value
                    .as_ref()
                    .and_then(super::pickers::day_of)
                    .map_or_else(|| "none".into(), |(y, m, d)| format!("{y}-{m:02}-{d:02}")),
            ),
            Fact::new("--placeholder", or_none(&o.placeholder)),
            Fact::new("--label", or_none(&o.label)),
        ],
        Kind::Color(o) => vec![
            Fact::new("--value", or_none(&o.value)),
            Fact::new("--label", or_none(&o.label)),
        ],
        Kind::Slider(o) => vec![
            Fact::new("--min", o.min.to_string()),
            Fact::new("--max", o.max.to_string()),
            Fact::new("--step", o.step.to_string()),
            Fact::new("--value", o.value.to_string()),
            Fact::new("whole numbers", yes(o.ints)),
            Fact::new("--label", or_none(&o.label)),
        ],
        Kind::Search(o) => vec![
            Fact::new("--placeholder", or_none(&o.placeholder)),
            Fact::new("--case-sensitive", yes(o.case_sensitive)),
            Fact::new("--columns", list_or(&o.columns, "every column")),
            Fact::new(
                "--for",
                list_or(&o.targets, "every table, tree, list and log"),
            ),
        ],
        Kind::Table(o) => vec![
            Fact::new("--columns", list_or(&o.columns, "every column")),
            Fact::new("--multi", yes(o.multi)),
            Fact::new("--index", yes(o.index)),
            Fact::new("--title", or_none(&o.title)),
        ],
        Kind::Tree(o) => vec![
            Fact::new("--walk", or_none(&o.walk)),
            Fact::new("--title", or_none(&o.title)),
        ],
        Kind::Menu { items } => vec![Fact::new("items", menu_text(items))],
    }
}

fn gap_text(gap: Option<f32>) -> String {
    gap.map_or_else(|| "8px (default)".into(), |g| format!("{g}px"))
}

fn size_text(size: &Size) -> String {
    match size {
        Size::Px(n) => format!("{n}px"),
        Size::Percent(n) => format!("{n}%"),
        Size::Fr(n) => format!("{n}fr"),
    }
}

fn list_or(list: &Option<Vec<String>>, all: &str) -> String {
    list.as_ref()
        .map_or_else(|| all.into(), |items| items.join(", "))
}

/// A menu's items as `File (Open, Save), Help`.
fn menu_text(items: &[MenuItem]) -> String {
    items
        .iter()
        .map(|item| {
            let key = item
                .key
                .as_ref()
                .map(|k| format!(" [{k}]"))
                .unwrap_or_default();
            if item.items.is_empty() {
                format!("{}{key}", item.name)
            } else {
                format!("{}{key} ({})", item.name, menu_text(&item.items))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `--width` and `--height`, or how the widget sizes itself without them.
fn layout_text(w: &Widget) -> String {
    let given: Vec<String> = [("--width", w.layout.width), ("--height", w.layout.height)]
        .into_iter()
        .filter_map(|(flag, size)| size.map(|s| format!("{flag} {}", size_text(&s))))
        .collect();
    let natural = if w.fills() {
        "fills its parent"
    } else {
        "natural size"
    };
    if given.is_empty() {
        natural.into()
    } else {
        format!("{}; otherwise {natural}", given.join(", "))
    }
}

fn source_text(source: &DataSource) -> String {
    match source {
        DataSource::From(id) => format!("follows {id} (--from)"),
        DataSource::FirstSelectable(id) => format!("follows {id}, the first table, tree or list"),
        DataSource::Items => "the items it was given".into(),
        DataSource::Fixed => "the text it was given".into(),
        DataSource::Walk(dir) => format!("the files under {dir} (--walk)"),
        DataSource::Own => "its own (--data, or piped into its subexpression)".into(),
        DataSource::Ancestor(id) => format!("{id}'s data"),
        DataSource::Pipeline => "the data piped into the GUI".into(),
    }
}

/// How much a data widget shows: rows, nodes or text.
fn shows_text(session: &Session, w: &Widget) -> Option<String> {
    let id = w.id.as_str();
    match &w.kind {
        Kind::Table(_) | Kind::List(_) | Kind::Log { .. } | Kind::Select(_) | Kind::Radio(_) => {
            let rows = session.rows(id);
            let visible = session.visible_of(id, &rows).len();
            let columns = text::columns_of(&rows);
            let mut out = format!("{} rows", rows.len());
            if visible != rows.len() {
                let _ = write!(out, ", {visible} after search");
            }
            if matches!(w.kind, Kind::Table(_)) && !columns.is_empty() {
                let _ = write!(out, "; columns {}", columns.join(", "));
            }
            Some(out)
        }
        Kind::Chart(_) => Some(format!("{} rows", session.rows(id).len())),
        Kind::Tree(_) => Some(format!("{} top-level nodes", session.tree(id).nodes.len())),
        Kind::Preview { .. } => Some(match session.preview_file(id) {
            Some(file) => format!("{}", file.display()),
            None => cut(&session.text(id)),
        }),
        Kind::Label(_) | Kind::Markdown { .. } => Some(cut(&session.text(id))),
        _ => None,
    }
}

fn selection_text(session: &Session, id: &str) -> String {
    let sel = session.selection(id);
    let mut parts = Vec::new();
    if let Some(row) = sel.highlight {
        parts.push(format!("row {row} highlighted"));
    }
    if let Some(path) = &sel.path {
        parts.push(format!("{path} highlighted"));
    }
    if !sel.checked.is_empty() {
        let rows: Vec<String> = sel.checked.iter().map(usize::to_string).collect();
        parts.push(format!("rows {} ticked", rows.join(", ")));
    }
    if parts.is_empty() {
        "nothing".into()
    } else {
        parts.join("; ")
    }
}

fn hooks_text(w: &Widget) -> String {
    let click = if matches!(w.kind, Kind::Button { .. }) {
        "its closure (click)"
    } else {
        "--on-click"
    };
    let hooks: Vec<&str> = [
        (w.hooks.on_click.is_some(), click),
        (w.hooks.on_change.is_some(), "--on-change"),
        (w.hooks.on_submit.is_some(), "--on-submit"),
        (w.hooks.on_select.is_some(), "--on-select"),
    ]
    .into_iter()
    .filter_map(|(set, name)| set.then_some(name))
    .collect();
    if hooks.is_empty() {
        "none".into()
    } else {
        hooks.join(", ")
    }
}

fn state_text(session: &Session, w: &Widget) -> String {
    let mut parts = Vec::new();
    if session.focused.as_deref() == Some(w.id.as_str()) {
        parts.push("used last (focused in the state record)");
    }
    if w.focus {
        parts.push("starts focused (--focus)");
    }
    if w.disabled {
        parts.push("disabled");
    }
    if parts.is_empty() {
        "enabled".into()
    } else {
        parts.join("; ")
    }
}

fn is_password(w: &Widget) -> bool {
    matches!(&w.kind, Kind::TextBox(o) if o.password)
}

/// Cut `text` to [`MAX_TEXT`] characters, marking the cut with `…`. Empty
/// text reads as `""`, so it doesn't look like a missing line.
fn cut(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None if text.is_empty() => "\"\"".into(),
        None => text.to_string(),
    }
}

/// A value as one short line: records as `{a: 1, b: x}` and lists as
/// `[1, 2]`, stopping after about [`MAX_TEXT`] characters however big the
/// value is.
///
/// # Arguments
///
/// * `value` - the value to show
/// * `config` - how numbers, dates and file sizes print
///
/// # Returns
///
/// At most [`MAX_TEXT`] characters, plus `…` when cut.
pub fn brief(value: &Value, config: &Config) -> String {
    let mut out = String::new();
    brief_into(value, config, &mut out);
    cut(&out)
}

fn brief_into(value: &Value, config: &Config, out: &mut String) {
    // `out` past the limit is cut anyway; writing more would only cost time.
    let room = |out: &String| out.len() <= MAX_TEXT * 4;
    match value {
        Value::List { vals, .. } => {
            out.push('[');
            for (i, v) in vals.iter().enumerate() {
                if !room(out) {
                    break;
                }
                if i > 0 {
                    out.push_str(", ");
                }
                brief_into(v, config, out);
            }
            out.push(']');
        }
        Value::Record { val, .. } => {
            out.push('{');
            for (i, (k, v)) in val.iter().enumerate() {
                if !room(out) {
                    break;
                }
                if i > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{k}: ");
                brief_into(v, config, out);
            }
            out.push('}');
        }
        Value::String { val, .. } => out.extend(val.chars().take(MAX_TEXT + 1)),
        Value::Nothing { .. } => out.push_str("null"),
        other => out.push_str(&text::cell_text(other, config)),
    }
}

/// What a user event did, as the log shows it.
///
/// # Arguments
///
/// * `session` - the window's session, for widget kinds and menu names
/// * `event` - the event, before the session handles it
///
/// # Returns
///
/// One line, with a `--password` textbox's text hidden.
pub fn describe_event(session: &Session, event: &Event) -> String {
    match event {
        Event::Click(_) => "click".into(),
        Event::Change(id, value) => {
            let hidden = session.widget(id).is_some_and(is_password);
            let shown = if hidden {
                HIDDEN.to_string()
            } else {
                brief(value, &session.config)
            };
            format!("change to {shown}")
        }
        Event::Submit(_) => "submit".into(),
        Event::Highlight(_, Some(row)) => format!("highlight row {row}"),
        Event::Highlight(_, None) | Event::HighlightPath(_, None) => "highlight nothing".into(),
        Event::HighlightPath(_, Some(path)) => format!("highlight {path}"),
        Event::Check(_, row, true) => format!("tick row {row}"),
        Event::Check(_, row, false) => format!("untick row {row}"),
        Event::Page(_, page) => format!("show page {page}"),
        Event::Sort(_, Some(sort)) if sort.descending => {
            format!("sort by {} down", sort.column)
        }
        Event::Sort(_, Some(sort)) => format!("sort by {} up", sort.column),
        Event::Sort(_, None) => "unsort".into(),
        Event::Focus(_) => "focus".into(),
        Event::Key(chord) => format!("key {chord}"),
        Event::Menu(menu, path) => match session.menu_item(menu, path) {
            Some(item) => format!("menu item {}", item.name),
            None => "menu item".into(),
        },
        Event::Refresh => "refresh tick".into(),
        Event::Confirm(true) => "answer OK".into(),
        Event::Confirm(false) => "answer Cancel".into(),
        Event::Close => "close".into(),
    }
}

/// The widget an event belongs to in the log: the one it names, or the
/// tab bar or menu it came from.
pub fn event_widget(event: &Event) -> Option<&str> {
    match event {
        Event::Page(bar, _) => Some(bar),
        Event::Menu(menu, _) => Some(menu),
        other => other.widget_id(),
    }
}

/// How long something took, as the log shows it: `12 ms`, `1.25 s`.
pub fn took(duration: Duration) -> String {
    let ms = duration.as_secs_f64() * 1000.0;
    if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

/// What a finished hook did, as the log shows it.
///
/// # Arguments
///
/// * `kind` - the event kind that ran it (`click`, `change`, ...)
/// * `outcome` - what its result means
/// * `elapsed` - how long it ran
pub fn describe_hook(kind: &str, outcome: &Outcome, elapsed: Duration) -> String {
    format!("{kind} hook {} after {}", outcome.summary(), took(elapsed))
}

/// What a finished source closure gave, as the log shows it.
///
/// # Arguments
///
/// * `result` - its value, or its error message
/// * `elapsed` - how long it ran
pub fn describe_source(result: &Result<Value, String>, elapsed: Duration) -> String {
    let what = match result {
        Ok(value) => format!("returned {}", text::shape(value)),
        Err(message) => format!("failed: {message}"),
    };
    format!("closure {what} after {}", took(elapsed))
}

/// One thing that happened in a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    /// Its number, counting from 1 when the window opened. Numbers stay
    /// with their entries as older ones drop off.
    pub seq: u64,
    /// Time since the window opened.
    pub at: Duration,
    /// The widget it happened to, if any.
    pub widget: Option<String>,
    pub text: String,
}

/// The last [`LOG_CAPACITY`] things that happened in a window: events,
/// the hooks and closures they started, and what those returned. A
/// `--refresh` hook is only counted, with its last result kept: one that
/// ticks every second would push everything else out.
#[derive(Debug)]
pub struct EventLog {
    opened: Instant,
    entries: VecDeque<LogEntry>,
    /// Entries pushed so far, dropped ones included.
    pushed: u64,
    refreshes: u64,
    last_refresh: Option<LogEntry>,
}

impl Default for EventLog {
    fn default() -> Self {
        Self {
            opened: Instant::now(),
            entries: VecDeque::with_capacity(LOG_CAPACITY),
            pushed: 0,
            refreshes: 0,
            last_refresh: None,
        }
    }
}

impl EventLog {
    /// Count a finished `--refresh` hook.
    ///
    /// # Arguments
    ///
    /// * `text` - what it did, as [`describe_hook`] says it
    pub fn refreshed(&mut self, text: String) {
        self.refreshes += 1;
        self.last_refresh = Some(LogEntry {
            seq: self.refreshes,
            at: self.opened.elapsed(),
            widget: None,
            text,
        });
    }

    /// How many `--refresh` hooks have finished, and the last one.
    pub fn refreshes(&self) -> (u64, Option<&LogEntry>) {
        (self.refreshes, self.last_refresh.as_ref())
    }

    /// Add an entry, dropping the oldest when the log is full.
    ///
    /// # Arguments
    ///
    /// * `widget` - the widget it happened to; `None` or empty for none
    /// * `text` - what happened
    pub fn push(&mut self, widget: Option<&str>, text: String) {
        if self.entries.len() == LOG_CAPACITY {
            self.entries.pop_front();
        }
        self.pushed += 1;
        self.entries.push_back(LogEntry {
            seq: self.pushed,
            at: self.opened.elapsed(),
            widget: widget.filter(|id| !id.is_empty()).map(str::to_string),
            text,
        });
    }

    /// Every entry, oldest first.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &LogEntry> {
        self.entries.iter()
    }

    /// The entries about widget `id`, oldest first.
    pub fn of<'a>(&'a self, id: &'a str) -> impl DoubleEndedIterator<Item = &'a LogEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.widget.as_deref() == Some(id))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use nu_protocol::{Config, Record, Value};

    use super::*;
    use crate::model::GuiApp;
    use crate::model::hooks::{Level, Notice, Update};
    use crate::model::widget::{ChoiceOptions, LabelOptions, TableOptions, TextBoxOptions};

    fn session(widgets: Vec<Widget>, data: Value) -> Session {
        let mut app = GuiApp::new();
        for w in widgets {
            app.push(w);
        }
        app.data = data;
        let mut session = Session::new(app, PathBuf::from("/"), Arc::new(Config::default()), None);
        session.start();
        session
    }

    fn rows() -> Value {
        let row = |name: &str, size: i64| {
            let mut r = Record::new();
            r.push("name", Value::test_string(name));
            r.push("size", Value::test_int(size));
            Value::test_record(r)
        };
        Value::test_list(vec![row("a", 1), row("b", 2), row("c", 3)])
    }

    fn fact<'a>(facts: &'a [Fact], name: &str) -> Option<&'a str> {
        facts
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.value.as_str())
    }

    fn table(id: &str) -> Widget {
        Widget::new(id.into(), false, Kind::Table(TableOptions::default()))
    }

    fn label(id: &str) -> Widget {
        Widget::new(id.into(), true, Kind::Label(LabelOptions::default()))
    }

    #[test]
    fn a_table_reports_its_rows_selection_and_followers() {
        let mut follower = label("label-0");
        follower.from = Some("files".into());
        let mut s = session(vec![table("files"), follower], rows());
        s.handle(Event::Highlight("files".into(), Some(1)));

        let facts = widget_facts(&s, "files");

        assert_eq!(fact(&facts, "id"), Some("files"));
        assert_eq!(fact(&facts, "command"), Some("gui table"));
        assert_eq!(fact(&facts, "inside"), Some("the window"));
        assert_eq!(fact(&facts, "data"), Some("the data piped into the GUI"));
        assert_eq!(fact(&facts, "shows"), Some("3 rows; columns name, size"));
        assert_eq!(fact(&facts, "selection"), Some("row 1 highlighted"));
        assert_eq!(fact(&facts, "followed by"), Some("label-0"));
        assert_eq!(fact(&facts, "hooks"), Some("none"));
        assert_eq!(fact(&facts, "size"), Some("fills its parent"));
    }

    #[test]
    fn a_follower_names_its_source_and_a_generated_id_says_so() {
        let mut follower = label("label-0");
        follower.from = Some("files".into());
        let s = session(vec![table("files"), follower], rows());

        let facts = widget_facts(&s, "label-0");

        assert_eq!(
            fact(&facts, "id"),
            Some("label-0 (generated; set one with --id)")
        );
        assert_eq!(fact(&facts, "data"), Some("follows files (--from)"));
        assert_eq!(fact(&facts, "--size"), Some("medium"));
    }

    #[test]
    fn a_password_is_never_shown() {
        let opts = TextBoxOptions {
            value: "hunter2".into(),
            password: true,
            ..TextBoxOptions::default()
        };
        let mut s = session(
            vec![Widget::new("pass".into(), false, Kind::TextBox(opts))],
            Value::test_nothing(),
        );
        let typed = Event::Change("pass".into(), Value::test_string("s3cret"));
        let logged = describe_event(&s, &typed);
        s.handle(typed);

        let facts = widget_facts(&s, "pass");

        assert_eq!(logged, "change to (hidden)");
        assert_eq!(fact(&facts, "value"), Some(HIDDEN));
        assert_eq!(fact(&facts, "--value"), Some(HIDDEN));
        assert!(
            facts
                .iter()
                .all(|f| !f.value.contains("s3cret") && !f.value.contains("hunter2"))
        );
    }

    #[test]
    fn widgets_inside_containers_name_their_path() {
        let mut row = Widget::new("row-0".into(), true, Kind::Row { gap: None });
        row.children.push(table("files"));
        row.set_data(rows(), Vec::new());
        let s = session(vec![row], Value::test_nothing());

        let facts = widget_facts(&s, "files");

        assert_eq!(fact(&facts, "inside"), Some("row-0"));
        assert_eq!(fact(&facts, "data"), Some("row-0's data"));
        assert_eq!(widget_facts(&s, "row-0")[3], Fact::new("children", "files"));
    }

    #[test]
    fn given_items_are_their_own_source() {
        let opts = ChoiceOptions {
            items: Some(vec![Value::test_string("x")]),
            ..ChoiceOptions::default()
        };
        let s = session(
            vec![Widget::new("pick".into(), false, Kind::Select(opts))],
            Value::test_nothing(),
        );

        assert_eq!(
            s.data_source("pick"),
            Some(DataSource::Items),
            "items given to the select"
        );
        assert_eq!(s.data_source("nope"), None);
    }

    #[test]
    fn brief_values_stay_short_however_big() {
        let config = Config::default();
        let big = Value::test_list((0..100_000).map(Value::test_int).collect());

        let text = brief(&big, &config);

        assert!(text.starts_with("[0, 1, 2"));
        assert!(text.ends_with('…'));
        assert_eq!(text.chars().count(), MAX_TEXT + 1);
        let mut r = Record::new();
        r.push("a", Value::test_int(1));
        r.push("b", Value::test_string("x"));
        assert_eq!(brief(&Value::test_record(r), &config), "{a: 1, b: x}");
        assert_eq!(brief(&Value::test_nothing(), &config), "null");
        assert_eq!(brief(&Value::test_string(""), &config), "\"\"");
    }

    #[test]
    fn hook_outcomes_read_as_what_they_did() {
        let update = Outcome::Update(Box::new(Update {
            values: vec![("status".into(), Value::test_string("ok"))],
            notice: Some(Notice {
                message: "saved".into(),
                level: Level::Success,
            }),
            ..Update::default()
        }));

        let text = describe_hook("click", &update, Duration::from_millis(12));

        assert_eq!(
            text,
            "click hook set status, showed a success toast after 12 ms"
        );
        assert_eq!(
            describe_hook(
                "key",
                &Outcome::Error("boom".into()),
                Duration::from_secs(2)
            ),
            "key hook failed: boom after 2.00 s"
        );
        let source = describe_source(&Ok(rows()), Duration::ZERO);
        assert_eq!(source, "closure returned 3 rows after 0 ms");
        let data = Outcome::Update(Box::new(Update {
            data: Some(Value::test_string("x")),
            ..Update::default()
        }));
        assert_eq!(data.summary(), "replaced the data with string");
    }

    #[test]
    fn events_name_what_happened() {
        let s = session(vec![table("files")], rows());
        let cases = [
            (Event::Click("b".into()), "click"),
            (Event::Highlight("files".into(), Some(2)), "highlight row 2"),
            (Event::Check("files".into(), 1, false), "untick row 1"),
            (Event::Key("ctrl-r".into()), "key ctrl-r"),
            (Event::Refresh, "refresh tick"),
        ];
        for (event, text) in cases {
            assert_eq!(describe_event(&s, &event), text);
        }
        assert_eq!(event_widget(&Event::Page("tab-0".into(), 1)), Some("tab-0"));
        assert_eq!(event_widget(&Event::Refresh), None);
    }

    #[test]
    fn the_log_keeps_the_newest_entries_by_widget() {
        let mut log = EventLog::default();
        for i in 0..LOG_CAPACITY + 5 {
            let widget = if i % 2 == 0 { "even" } else { "odd" };
            log.push(Some(widget), format!("event {i}"));
        }
        log.push(Some(""), "a key no widget fired".into());

        let first = log.entries().next().cloned();
        let last = log.entries().next_back().cloned();

        assert_eq!(log.entries().count(), LOG_CAPACITY);
        assert_eq!(
            first.map(|e| (e.seq, e.text)),
            Some((7, "event 6".to_string())),
            "numbers count from 1 and stay with their entries"
        );
        assert_eq!(
            last.map(|e| (e.seq, e.widget)),
            Some((LOG_CAPACITY as u64 + 6, None))
        );
        assert!(log.of("odd").all(|e| e.widget.as_deref() == Some("odd")));
        assert_eq!(log.of("even").count(), LOG_CAPACITY / 2);

        log.refreshed("refresh hook returned nothing after 1 ms".into());
        log.refreshed("refresh hook returned nothing after 2 ms".into());
        let (count, last) = log.refreshes();
        assert_eq!(count, 2);
        assert_eq!(
            last.map(|e| e.text.as_str()),
            Some("refresh hook returned nothing after 2 ms")
        );
        assert_eq!(log.entries().count(), LOG_CAPACITY, "ticks stay out");
    }
}
