//! The running state of one window, without any GPUI types.
//!
//! The GPUI view and `gui debug` both drive a [`Session`]: they feed it
//! [`Event`]s, carry out the [`Effect`]s it returns (closures run on the
//! plugin call thread), and hand closure results back with
//! [`Session::hook_done`] and [`Session::source_done`]. The view then draws
//! from the session's state. Keeping this free of GPUI lets the whole
//! interaction model be tested without a window.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use nu_protocol::engine::Closure;
use nu_protocol::{Config, Record, Span, Value};

use super::app::GuiApp;
use super::hooks::{self, Level, MarkdownPage, Notice, Outcome, Update};
use super::ls_colors::FileColors;
use super::text;
use super::theme::ThemeChoice;
use super::tree::{self, TreeNode};
use super::type_colors::TypeColors;
use super::widget::{Kind, LabelPlacement, Widget};

/// Something the user did.
#[derive(Debug, Clone)]
pub enum Event {
    /// A button was pressed.
    Click(String),
    /// An input's value changed (typing, a checkbox click, a slider drag).
    Change(String, Value),
    /// Enter in a textbox; a double-click or Enter on a row.
    Submit(String),
    /// The highlighted item of a table, list, select or radio changed.
    Highlight(String, Option<usize>),
    /// The highlighted node of a tree changed (its path).
    HighlightPath(String, Option<String>),
    /// A row's check box in a `--multi` table or list was toggled.
    Check(String, usize, bool),
    /// A tab bar switched pages. The id is the bar's first tab.
    Page(String, usize),
    Focus(String),
    /// A key chord was pressed that a `gui bind` or menu item may claim.
    Key(String),
    /// A menu item was picked: the menu's id and the item's index path.
    Menu(String, Vec<usize>),
    /// `gui run --refresh` ticked.
    Refresh,
    /// The user closed the window.
    Close,
}

impl Event {
    /// The widget the user interacted with, if the event names one.
    pub fn widget_id(&self) -> Option<&str> {
        match self {
            Event::Click(id)
            | Event::Change(id, _)
            | Event::Submit(id)
            | Event::Highlight(id, _)
            | Event::HighlightPath(id, _)
            | Event::Check(id, _, _)
            | Event::Focus(id) => Some(id),
            _ => None,
        }
    }
}

/// Something the driver has to do for the session.
#[derive(Debug, Clone)]
pub enum Effect {
    /// Run a hook; give its result to [`Session::hook_done`]. Its input is
    /// the state record with this `event`, built by
    /// [`Session::state_record`] just before it runs, so a hook sees what
    /// the hooks before it changed.
    Hook {
        closure: Closure,
        event: Value,
    },
    /// Run a widget's source closure; give the result to [`Session::source_done`].
    Source {
        id: String,
        generation: u64,
        closure: Closure,
        input: Value,
    },
    Notify(Notice),
    /// Give this widget keyboard focus.
    Focus(String),
    Dialog(MarkdownPage),
    Title(String),
    /// Draw the window in this theme.
    Theme(ThemeChoice),
    /// Close the window; [`Session::result`] is the record `gui run` returns.
    Close,
}

/// What a data widget shows.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub value: Value,
    /// A source closure is running for it.
    pub pending: bool,
    pub error: Option<String>,
}

/// Highlighted and checked rows, as indexes into the widget's full rows.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub highlight: Option<usize>,
    pub checked: BTreeSet<usize>,
    /// The highlighted tree node.
    pub path: Option<String>,
}

/// Where a widget's content comes from, by the data rules: its `--from`
/// widget, else its own data, else an ancestor's, else the pipeline's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataSource {
    /// The widget's current value, as `--from` reads it.
    From(String),
    /// A preview without `--from` follows the first table, tree or list.
    FirstSelectable(String),
    /// The items given to a radio, select or list.
    Items,
    /// The text or path given to a label, markdown or image.
    Fixed,
    /// A `gui tree --walk` directory.
    Walk(String),
    /// Its own `--data`, or what was piped into its subexpression.
    Own,
    /// The data of the container with this id.
    Ancestor(String),
    /// The data piped into the GUI, or a hook's replacement for it.
    Pipeline,
}

#[derive(Debug, Clone)]
enum Finish {
    Submit(Value),
    Quit,
}

pub struct Session {
    pub app: GuiApp,
    /// The pipeline's data, until a hook replaces it.
    pub data: Value,
    pub cwd: PathBuf,
    pub config: Arc<Config>,
    /// `gui run`'s hook, run on each `--refresh` tick.
    pub refresh: Option<Closure>,
    pub title: Option<String>,
    pub focused: Option<String>,
    values: HashMap<String, Value>,
    resolved: HashMap<String, Resolved>,
    selection: HashMap<String, Selection>,
    /// Selected page per tab bar, keyed by the bar's first tab id.
    pages: HashMap<String, usize>,
    /// Bumped when what a widget shows changes, so the view knows to
    /// reload rows into its GPUI state.
    revisions: HashMap<String, u64>,
    /// Bumped when a hook sets a widget's value, so the view pushes the new
    /// value into the on-screen control. Typing doesn't bump it.
    value_revisions: HashMap<String, u64>,
    generations: HashMap<String, u64>,
    ancestors: HashMap<String, Vec<String>>,
    last_selectable: Option<String>,
    finish: Option<Finish>,
    /// Notices shown so far, for `gui debug`.
    pub notices: Vec<Notice>,
    /// Dialogs opened so far, for `gui debug`.
    pub dialogs: Vec<MarkdownPage>,
    /// The page a hook docked on the right, while it is open, and a count
    /// that tells the window it changed.
    panel: Option<MarkdownPage>,
    panel_revision: u64,
    /// The record hooks keep their own state in, as `vars`.
    vars: Record,
    /// The line each preview was last asked to show, and a count that
    /// tells a new request from an old one.
    scrolls: HashMap<String, (usize, u64)>,
    scroll_requests: u64,
    /// The theme a hook last asked for, for `gui debug`.
    theme: Option<ThemeChoice>,
    /// `LS_COLORS` for the file names in tables, lists and directory trees;
    /// `None` when `$env.config.ls.use_ls_colors` is off.
    file_colors: Option<FileColors>,
    /// `color_config`'s colors for values by type, and for table headers.
    type_colors: Arc<TypeColors>,
}

impl Session {
    pub fn new(app: GuiApp, cwd: PathBuf, config: Arc<Config>, refresh: Option<Closure>) -> Self {
        let data = app.data.clone();
        let ancestors = app.ancestors();
        let title = app.iter().into_iter().find_map(|w| match &w.kind {
            Kind::Label(opts) if opts.placement == LabelPlacement::Titlebar => opts.text.clone(),
            _ => None,
        });
        let focused = app
            .iter()
            .into_iter()
            .find(|w| w.focus)
            .map(|w| w.id.clone());
        let panel = app.panel.clone();
        Self {
            app,
            data,
            cwd,
            config,
            refresh,
            title,
            focused,
            values: HashMap::new(),
            resolved: HashMap::new(),
            selection: HashMap::new(),
            pages: HashMap::new(),
            revisions: HashMap::new(),
            value_revisions: HashMap::new(),
            generations: HashMap::new(),
            ancestors,
            last_selectable: None,
            finish: None,
            notices: Vec::new(),
            dialogs: Vec::new(),
            panel,
            panel_revision: 0,
            vars: Record::new(),
            scrolls: HashMap::new(),
            scroll_requests: 0,
            theme: None,
            file_colors: None,
            type_colors: Arc::default(),
        }
    }

    /// The theme a hook last asked for; `None` when none has.
    pub fn theme(&self) -> Option<ThemeChoice> {
        self.theme
    }

    /// Set the colors the view draws with.
    ///
    /// # Arguments
    ///
    /// * `file_colors` - `LS_COLORS` for file names, or `None` to draw them
    ///   plain
    /// * `type_colors` - `color_config`'s colors for values by type
    pub fn set_colors(&mut self, file_colors: Option<FileColors>, type_colors: TypeColors) {
        self.file_colors = file_colors;
        self.type_colors = Arc::new(type_colors);
    }

    /// `LS_COLORS` for file names; `None` when they are drawn plain.
    pub fn file_colors(&self) -> Option<&FileColors> {
        self.file_colors.as_ref()
    }

    /// `color_config`'s colors for values by type, and for table headers.
    pub fn type_colors(&self) -> &Arc<TypeColors> {
        &self.type_colors
    }

    /// Set initial values and resolve every widget's content. Returns the
    /// source closures to run.
    pub fn start(&mut self) -> Vec<Effect> {
        let widgets: Vec<Widget> = self.app.iter().into_iter().cloned().collect();
        for w in &widgets {
            if let Some(v) = initial_value(&w.kind) {
                self.values.insert(w.id.clone(), v);
            }
            if let Kind::Tab { .. } = w.kind {
                self.pages.entry(self.tab_group_of(&w.id)).or_insert(0);
            }
        }
        let mut effects = Vec::new();
        for w in &widgets {
            effects.extend(self.resolve(&w.id));
        }
        effects
    }

    pub fn is_finished(&self) -> bool {
        self.finish.is_some()
    }

    // ---------------------------------------------------------------
    // Reading state (the view draws from these)
    // ---------------------------------------------------------------

    pub fn widget(&self, id: &str) -> Option<&Widget> {
        self.app.widget(id)
    }

    pub fn value(&self, id: &str) -> Option<&Value> {
        self.values.get(id)
    }

    pub fn resolved(&self, id: &str) -> Option<&Resolved> {
        self.resolved.get(id)
    }

    pub fn selection(&self, id: &str) -> Selection {
        self.selection.get(id).cloned().unwrap_or_default()
    }

    pub fn revision(&self, id: &str) -> u64 {
        self.revisions.get(id).copied().unwrap_or(0)
    }

    pub fn value_revision(&self, id: &str) -> u64 {
        self.value_revisions.get(id).copied().unwrap_or(0)
    }

    /// The line a hook last asked preview `id` to show, counted from 1,
    /// and the number of that request.
    pub fn scroll(&self, id: &str) -> Option<(usize, u64)> {
        self.scrolls.get(id).copied()
    }

    /// Selected page of the tab bar `first_tab` starts.
    pub fn page(&self, first_tab: &str) -> usize {
        self.pages.get(first_tab).copied().unwrap_or(0)
    }

    /// Every row a data widget has, before search filtering.
    pub fn rows(&self, id: &str) -> Vec<Value> {
        let Some(w) = self.widget(id) else {
            return Vec::new();
        };
        let resolved = self
            .resolved
            .get(id)
            .map(|r| r.value.clone())
            .unwrap_or_else(|| Value::nothing(Span::unknown()));
        match &w.kind {
            Kind::Select(opts) | Kind::Radio(opts) | Kind::List(opts) => match &opts.items {
                Some(items) => items.clone(),
                None => text::rows_of(&resolved),
            },
            Kind::Log { max_lines } => {
                let rows = text::rows_of(&resolved);
                let skip = rows.len().saturating_sub(*max_lines);
                rows.into_iter().skip(skip).collect()
            }
            _ => text::rows_of(&resolved),
        }
    }

    /// Indexes of the rows a search lets through, in order.
    pub fn visible(&self, id: &str) -> Vec<usize> {
        self.visible_of(id, &self.rows(id))
    }

    /// [`Session::visible`] for `rows`, the widget's [`Session::rows`], when
    /// the caller has them already.
    ///
    /// # Returns
    ///
    /// The indexes into `rows` of the rows the searches on `id` let through.
    pub fn visible_of(&self, id: &str, rows: &[Value]) -> Vec<usize> {
        let searches = self.searches_for(id);
        rows.iter()
            .enumerate()
            .filter(|(_, row)| {
                searches
                    .iter()
                    .all(|(query, opts)| self.row_matches(row, query, opts))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The columns of what `id` shows that pipeline metadata marks as
    /// paths. Only rows straight from a pipeline have metadata: rows from a
    /// `--from` widget, a source closure, `--data`, `--items` or a hook have
    /// none.
    ///
    /// # Returns
    ///
    /// The path columns; empty for a widget without them.
    pub fn path_columns(&self, id: &str) -> &[String] {
        let Some(w) = self.widget(id) else {
            return &[];
        };
        let given_items = matches!(
            &w.kind,
            Kind::Select(opts) | Kind::Radio(opts) | Kind::List(opts) if opts.items.is_some()
        );
        if given_items || w.from.is_some() || w.source.is_some() {
            return &[];
        }
        match self.data_owner(w) {
            Some(owner) => owner.path_columns(),
            None => &self.app.path_columns,
        }
    }

    /// The text a label, markdown or preview shows.
    pub fn text(&self, id: &str) -> String {
        if let Some(Value::String { val, .. }) = self.values.get(id) {
            return val.clone();
        }
        self.resolved
            .get(id)
            .map(|r| match &r.error {
                Some(err) => err.clone(),
                None => text::block_text(&r.value, &self.config),
            })
            .unwrap_or_default()
    }

    /// The file a preview shows the text of, so the view can pick its
    /// grammar.
    ///
    /// # Arguments
    ///
    /// * `id` - the preview's id
    ///
    /// # Returns
    ///
    /// The file's path, or `None` when `id` isn't a preview, the preview
    /// runs a closure, a hook set its text, or its row names no file.
    pub fn preview_file(&self, id: &str) -> Option<PathBuf> {
        let w = self.widget(id)?;
        if !matches!(w.kind, Kind::Preview { .. })
            || w.source.is_some()
            || matches!(self.values.get(id), Some(Value::String { .. }))
        {
            return None;
        }
        text::preview_file(&self.input_for(w), &self.cwd)
    }

    /// The nodes of a tree widget.
    pub fn tree(&self, id: &str) -> Vec<TreeNode> {
        let Some(w) = self.widget(id) else {
            return Vec::new();
        };
        match &w.kind {
            Kind::Tree(opts) => match &opts.walk {
                Some(dir) => tree::walk(&text::resolve_path(&self.cwd, dir)),
                None => tree::from_value(
                    &self
                        .resolved
                        .get(id)
                        .map(|r| r.value.clone())
                        .unwrap_or_else(|| Value::nothing(Span::unknown())),
                    &self.config,
                ),
            },
            _ => Vec::new(),
        }
    }

    /// A progress bar's fill, from 0 to 1.
    pub fn progress(&self, id: &str) -> f64 {
        let Some(Widget {
            kind: Kind::Progress { total, .. },
            ..
        }) = self.widget(id)
        else {
            return 0.0;
        };
        let number = self
            .values
            .get(id)
            .and_then(|v| v.as_float().ok())
            .unwrap_or(0.0);
        let fraction = match total {
            Some(t) if *t > 0.0 => number / t,
            _ => number,
        };
        fraction.clamp(0.0, 1.0)
    }

    /// The containers `id` is inside, outermost first.
    pub fn ancestors_of(&self, id: &str) -> &[String] {
        self.ancestors.get(id).map_or(&[], Vec::as_slice)
    }

    /// What `values.<id>` holds in the state record hooks receive.
    ///
    /// # Returns
    ///
    /// The value, or `None` for an unknown id or a widget without a value
    /// (buttons, containers, previews).
    pub fn state_value(&self, id: &str) -> Option<Value> {
        self.widget(id).and_then(|w| self.widget_value(w))
    }

    /// Where the content of `id` comes from.
    ///
    /// # Returns
    ///
    /// The source, or `None` for an unknown id or a widget that shows no
    /// data (buttons, inputs, containers).
    pub fn data_source(&self, id: &str) -> Option<DataSource> {
        let w = self.widget(id)?;
        if !w.kind.shows_data() {
            return None;
        }
        if let Some(from) = &w.from {
            return Some(DataSource::From(from.clone()));
        }
        let fixed = match &w.kind {
            Kind::Select(o) | Kind::Radio(o) | Kind::List(o) if o.items.is_some() => {
                return Some(DataSource::Items);
            }
            Kind::Tree(o) => {
                if let Some(dir) = &o.walk {
                    return Some(DataSource::Walk(dir.clone()));
                }
                false
            }
            Kind::Label(o) => o.text.is_some(),
            Kind::Markdown { text } => text.is_some(),
            Kind::Image { path } => path.is_some(),
            Kind::Preview { .. } if w.data.is_none() => {
                if let Some(first) = self.default_preview_source(id) {
                    return Some(DataSource::FirstSelectable(first));
                }
                false
            }
            _ => false,
        };
        if fixed && w.data.is_none() {
            return Some(DataSource::Fixed);
        }
        Some(match self.data_owner(w) {
            Some(owner) if owner.id == w.id => DataSource::Own,
            Some(owner) => DataSource::Ancestor(owner.id.clone()),
            None => DataSource::Pipeline,
        })
    }

    /// The page docked on the right, if one is open, and a count that
    /// changes each time a hook sets or closes it.
    pub fn panel(&self) -> Option<(&MarkdownPage, u64)> {
        self.panel.as_ref().map(|p| (p, self.panel_revision))
    }

    /// Show `page` in the docked panel, or close the panel.
    pub fn set_panel(&mut self, page: Option<MarkdownPage>) {
        self.panel = page;
        self.panel_revision += 1;
    }

    /// The state record hooks receive and `gui run` returns:
    /// `{action, event, focused, selected, page, values, vars, panel, title}`,
    /// with `panel` only while one is open.
    pub fn state_record(&self, event: Option<Value>) -> Value {
        let span = Span::unknown();
        let mut rec = Record::new();
        let action = match &self.finish {
            Some(Finish::Submit(_)) => "submit",
            Some(Finish::Quit) => "quit",
            None => "running",
        };
        rec.push("action", Value::string(action, span));
        if let Some(event) = event {
            rec.push("event", event);
        }
        rec.push(
            "focused",
            self.focused
                .as_ref()
                .map(|f| Value::string(f.clone(), span))
                .unwrap_or_else(|| Value::nothing(span)),
        );
        let selected = match &self.finish {
            Some(Finish::Submit(v)) => v.clone(),
            _ => self.selected_value(),
        };
        rec.push("selected", selected);
        let first_bar = self
            .app
            .iter()
            .into_iter()
            .find(|w| matches!(w.kind, Kind::Tab { .. }))
            .map(|w| self.tab_group_of(&w.id));
        if let Some(bar) = first_bar {
            rec.push("page", Value::int(self.page(&bar) as i64, span));
        }
        let mut values = Record::new();
        for w in self.app.iter() {
            if let Some(v) = self.widget_value(w) {
                values.push(w.id.clone(), v);
            }
        }
        rec.push("values", Value::record(values, span));
        rec.push("vars", Value::record(self.vars.clone(), span));
        if let Some(panel) = &self.panel {
            rec.push("panel", panel.to_value(span));
        }
        if let Some(title) = &self.title {
            rec.push("title", Value::string(title.clone(), span));
        }
        Value::record(rec, span)
    }

    /// The record `gui run` returns once the window has closed.
    pub fn result(&self) -> Value {
        self.state_record(None)
    }

    // ---------------------------------------------------------------
    // Events
    // ---------------------------------------------------------------

    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        if self.finish.is_some() {
            return Vec::new();
        }
        if let Some(id) = event.widget_id() {
            self.focused = Some(id.to_string());
        }
        match event {
            Event::Click(id) => {
                let hook = self.widget(&id).and_then(|w| w.hooks.on_click.clone());
                self.hook_effect(hook, &id, "click", Value::nothing(Span::unknown()))
            }
            Event::Change(id, value) => {
                self.values.insert(id.clone(), value.clone());
                let mut effects = self.resolve_dependents(&id);
                if let Some(Kind::Search(_)) = self.widget(&id).map(|w| &w.kind) {
                    effects.extend(self.bump_search_targets(&id));
                }
                let hook = self.widget(&id).and_then(|w| w.hooks.on_change.clone());
                effects.extend(self.hook_effect(hook, &id, "change", value));
                effects
            }
            Event::Submit(id) => self.submit(&id),
            Event::Highlight(id, index) => {
                let changed = {
                    let sel = self.selection.entry(id.clone()).or_default();
                    let changed = sel.highlight != index;
                    sel.highlight = index;
                    changed
                };
                self.last_selectable = Some(id.clone());
                if !changed {
                    return Vec::new();
                }
                self.highlight_changed(&id)
            }
            Event::HighlightPath(id, path) => {
                let changed = {
                    let sel = self.selection.entry(id.clone()).or_default();
                    let changed = sel.path != path;
                    sel.path = path;
                    changed
                };
                self.last_selectable = Some(id.clone());
                if !changed {
                    return Vec::new();
                }
                self.highlight_changed(&id)
            }
            Event::Check(id, index, on) => {
                let sel = self.selection.entry(id.clone()).or_default();
                if on {
                    sel.checked.insert(index);
                } else {
                    sel.checked.remove(&index);
                }
                // The check boxes are drawn from the view's copy of the
                // checked set; this tells it to take the new one. The rows
                // revision stays, so a sorted table keeps its order.
                *self.value_revisions.entry(id.clone()).or_insert(0) += 1;
                self.last_selectable = Some(id.clone());
                let value = self
                    .widget(&id)
                    .and_then(|w| self.widget_value(w))
                    .unwrap_or_else(|| Value::nothing(Span::unknown()));
                let hook = self.widget(&id).and_then(|w| w.hooks.on_select.clone());
                self.hook_effect(hook, &id, "check", value)
            }
            Event::Page(bar, page) => {
                self.pages.insert(bar, page);
                Vec::new()
            }
            Event::Focus(id) => {
                self.focused = Some(id);
                Vec::new()
            }
            Event::Key(chord) => {
                let chord = normalize_chord(&chord);
                let bind = self
                    .app
                    .binds
                    .iter()
                    .rev()
                    .find(|b| normalize_chord(&b.chord) == chord)
                    .map(|b| b.closure.clone());
                let hook = bind.or_else(|| self.menu_hook_for_key(&chord));
                self.hook_effect(hook, "", "key", Value::string(chord, Span::unknown()))
            }
            Event::Menu(id, path) => {
                let hook = self.menu_item(&id, &path).and_then(|i| i.action.clone());
                let name = self
                    .menu_item(&id, &path)
                    .map(|i| i.name.clone())
                    .unwrap_or_default();
                self.hook_effect(hook, &id, "menu", Value::string(name, Span::unknown()))
            }
            Event::Refresh => {
                let hook = self.refresh.clone();
                self.hook_effect(hook, "", "refresh", Value::nothing(Span::unknown()))
            }
            Event::Close => {
                self.finish = Some(Finish::Quit);
                vec![Effect::Close]
            }
        }
    }

    /// A value that is still changing (a slider being dragged): update it and
    /// the widgets that follow it, but run no hooks.
    pub fn preview_value(&mut self, id: &str, value: Value) -> Vec<Effect> {
        if self.finish.is_some() {
            return Vec::new();
        }
        self.values.insert(id.to_string(), value);
        self.resolve_dependents(id)
    }

    /// A hook finished. `Err` is the hook's error message.
    pub fn hook_done(&mut self, result: Result<Value, String>) -> Vec<Effect> {
        self.apply_outcome(hooks::outcome(result))
    }

    /// Carry out what a finished hook's result means, for a driver that
    /// looked at the [`Outcome`] first (the window logs it).
    ///
    /// # Returns
    ///
    /// The effects the outcome leads to; none once the window has closed.
    pub fn apply_outcome(&mut self, outcome: Outcome) -> Vec<Effect> {
        if self.finish.is_some() {
            return Vec::new();
        }
        match outcome {
            Outcome::Nothing => Vec::new(),
            Outcome::Submit(selected) => {
                let selected = selected.unwrap_or_else(|| self.selected_value());
                self.finish = Some(Finish::Submit(selected));
                vec![Effect::Close]
            }
            Outcome::Quit => {
                self.finish = Some(Finish::Quit);
                vec![Effect::Close]
            }
            Outcome::Update(update) => self.apply_update(*update),
            Outcome::Error(message) => {
                let notice = Notice {
                    message,
                    level: Level::Error,
                };
                self.notices.push(notice.clone());
                vec![Effect::Notify(notice)]
            }
        }
    }

    /// A source closure finished. Stale results (an older generation) are dropped.
    pub fn source_done(
        &mut self,
        id: &str,
        generation: u64,
        result: Result<Value, String>,
    ) -> Vec<Effect> {
        if self.generations.get(id).copied() != Some(generation) {
            return Vec::new();
        }
        let resolved = match result {
            Ok(value) => Resolved {
                value,
                pending: false,
                error: None,
            },
            Err(err) => Resolved {
                value: Value::nothing(Span::unknown()),
                pending: false,
                error: Some(err),
            },
        };
        self.set_resolved(id, resolved)
    }

    // ---------------------------------------------------------------
    // Internals
    // ---------------------------------------------------------------

    fn hook_effect(
        &self,
        hook: Option<Closure>,
        id: &str,
        kind: &str,
        value: Value,
    ) -> Vec<Effect> {
        match hook {
            Some(closure) => vec![Effect::Hook {
                closure,
                event: hooks::event_record(id, kind, value, Span::unknown()),
            }],
            None => Vec::new(),
        }
    }

    fn submit(&mut self, id: &str) -> Vec<Effect> {
        let Some(w) = self.widget(id).cloned() else {
            return Vec::new();
        };
        let value = match &w.kind {
            Kind::TextBox(_) => self
                .values
                .get(id)
                .cloned()
                .unwrap_or_else(|| Value::string("", Span::unknown())),
            _ => self.selection_of(&w),
        };
        if w.hooks.on_submit.is_some() {
            return self.hook_effect(w.hooks.on_submit.clone(), id, "submit", value);
        }
        // Without a hook, Enter on a single-line textbox or a row submits
        // the window, as in `tui`.
        let submits = match &w.kind {
            Kind::TextBox(opts) => opts.rows.is_none(),
            Kind::Table(_) | Kind::Tree(_) | Kind::List(_) => true,
            _ => false,
        };
        if submits {
            self.last_selectable = Some(id.to_string());
            self.finish = Some(Finish::Submit(value));
            vec![Effect::Close]
        } else {
            Vec::new()
        }
    }

    fn highlight_changed(&mut self, id: &str) -> Vec<Effect> {
        let mut effects = self.resolve_dependents(id);
        let Some(w) = self.widget(id).cloned() else {
            return effects;
        };
        let value = self
            .widget_value(&w)
            .unwrap_or_else(|| Value::nothing(Span::unknown()));
        let hook = match &w.kind {
            Kind::Select(_) | Kind::Radio(_) => w.hooks.on_change.clone(),
            _ => w.hooks.on_select.clone(),
        };
        if matches!(w.kind, Kind::Select(_) | Kind::Radio(_)) {
            self.values.insert(id.to_string(), self.selection_of(&w));
        }
        effects.extend(self.hook_effect(hook, id, "select", value));
        effects
    }

    fn apply_update(&mut self, update: Update) -> Vec<Effect> {
        let mut effects = Vec::new();
        if let Some(data) = update.data {
            // A hook's data has no pipeline metadata.
            self.data = data;
            self.app.path_columns.clear();
            let ids: Vec<String> = self
                .app
                .iter()
                .into_iter()
                .filter(|w| self.follows_shared_data(w))
                .map(|w| w.id.clone())
                .collect();
            for id in ids {
                effects.extend(self.resolve(&id));
            }
        }
        for (id, value) in update.values {
            effects.extend(self.set_value(&id, value));
        }
        for (id, row) in update.select {
            effects.extend(self.select(&id, row));
        }
        for (id, line) in update.scroll {
            effects.extend(self.scroll_to(&id, line));
        }
        if let Some(id) = update.focus {
            effects.extend(self.focus(&id));
        }
        for (name, value) in update.vars {
            self.vars.insert(name, value);
        }
        if let Some(dialog) = update.dialog {
            self.dialogs.push(dialog.clone());
            effects.push(Effect::Dialog(dialog));
        }
        if let Some(panel) = update.panel {
            self.set_panel(panel);
        }
        if let Some(theme) = update.theme {
            self.theme = Some(theme);
            effects.push(Effect::Theme(theme));
        }
        if let Some(title) = update.title {
            self.title = Some(title.clone());
            effects.push(Effect::Title(title));
        }
        if let Some(notice) = update.notice {
            self.notices.push(notice.clone());
            effects.push(Effect::Notify(notice));
        }
        effects
    }

    /// Give a widget a value from a hook. What "value" means depends on the
    /// widget; see the `{action: update}` docs in README.md.
    fn set_value(&mut self, id: &str, value: Value) -> Vec<Effect> {
        let Some(w) = self.widget(id).cloned() else {
            return self.warn(format!("update: no widget has the id '{id}'"));
        };
        let span = Span::unknown();
        let mut effects = Vec::new();
        match &w.kind {
            Kind::TextBox(_) | Kind::Search(_) => {
                let text = value.coerce_string().unwrap_or_default();
                self.values.insert(id.into(), Value::string(text, span));
                if let Kind::Search(_) = w.kind {
                    self.bump_search_targets(id);
                }
                effects.extend(self.resolve_dependents(id));
            }
            Kind::Checkbox { .. } | Kind::Switch { .. } => {
                let on = value.as_bool().unwrap_or(false);
                self.values.insert(id.into(), Value::bool(on, span));
                effects.extend(self.resolve_dependents(id));
            }
            Kind::Slider(opts) => {
                let n = value
                    .as_float()
                    .unwrap_or(opts.value)
                    .clamp(opts.min, opts.max);
                self.values.insert(id.into(), slider_value(n, opts.ints));
                effects.extend(self.resolve_dependents(id));
            }
            Kind::Progress { .. } => {
                let n = value.as_float().unwrap_or(0.0);
                self.values.insert(id.into(), Value::float(n, span));
            }
            Kind::Label(_) | Kind::Markdown { .. } | Kind::Button { .. } | Kind::Image { .. } => {
                let text = value.coerce_string().unwrap_or_default();
                self.values.insert(id.into(), Value::string(text, span));
                effects.extend(self.resolve_dependents(id));
            }
            Kind::Select(_) | Kind::Radio(_) | Kind::List(_) => {
                let rows = self.rows(id);
                let index = match &value {
                    Value::Int { val, .. } => usize::try_from(*val).ok(),
                    Value::Nothing { .. } => None,
                    other => rows.iter().position(|r| r == other),
                };
                effects.extend(self.set_highlight(id, index));
            }
            Kind::Tab { .. } => {
                if value.as_bool().unwrap_or(false) {
                    let bar = self.tab_group_of(id);
                    if let Some(page) = self.tab_index(id) {
                        self.pages.insert(bar, page);
                    }
                }
            }
            _ => {
                // Tables, trees, logs, charts, previews: the value is new data.
                if let Some(target) = self.widget_mut(id) {
                    target.set_data(value, Vec::new());
                    target.source = None;
                    target.from = None;
                }
                effects.extend(self.resolve(id));
                let below: Vec<String> = self
                    .widget(id)
                    .map(|w| {
                        let mut ids = Vec::new();
                        for c in &w.children {
                            c.for_each(&mut |d| ids.push(d.id.clone()));
                        }
                        ids
                    })
                    .unwrap_or_default();
                for d in below {
                    effects.extend(self.resolve(&d));
                }
            }
        }
        *self.value_revisions.entry(id.into()).or_insert(0) += 1;
        *self.revisions.entry(id.into()).or_insert(0) += 1;
        effects
    }

    /// Highlight row `row` of a table, list, select or radio for a hook,
    /// and scroll it into view. The widget's `--on-select` or `--on-change`
    /// hook runs even when the row is the one already highlighted, since the
    /// same update may have given the widget new rows.
    fn select(&mut self, id: &str, row: Option<usize>) -> Vec<Effect> {
        let Some(w) = self.widget(id) else {
            return self.warn(format!("select: no widget has the id '{id}'"));
        };
        if !matches!(
            w.kind,
            Kind::Table(_) | Kind::List(_) | Kind::Select(_) | Kind::Radio(_)
        ) {
            return self.warn(format!(
                "select: '{id}' is a {}, not a table, list, select or radio",
                w.kind.type_name()
            ));
        }
        let effects = self.set_highlight(id, row);
        *self.value_revisions.entry(id.into()).or_insert(0) += 1;
        effects
    }

    /// Highlight `row` of a selectable widget, or nothing when it's past the
    /// last row, and update what follows it.
    fn set_highlight(&mut self, id: &str, row: Option<usize>) -> Vec<Effect> {
        let len = self.rows(id).len();
        self.selection.entry(id.into()).or_default().highlight = row.filter(|r| *r < len);
        self.highlight_changed(id)
    }

    /// Ask preview `id` to show `line`, counted from 1.
    fn scroll_to(&mut self, id: &str, line: usize) -> Vec<Effect> {
        match self.widget(id).map(|w| &w.kind) {
            Some(Kind::Preview { .. }) => {
                self.scroll_requests += 1;
                self.scrolls.insert(id.into(), (line, self.scroll_requests));
                Vec::new()
            }
            Some(kind) => {
                let kind = kind.type_name();
                self.warn(format!("scroll: '{id}' is a {kind}, not a preview"))
            }
            None => self.warn(format!("scroll: no widget has the id '{id}'")),
        }
    }

    /// Give widget `id` keyboard focus.
    fn focus(&mut self, id: &str) -> Vec<Effect> {
        if self.widget(id).is_none() {
            return self.warn(format!("focus: no widget has the id '{id}'"));
        }
        self.focused = Some(id.into());
        vec![Effect::Focus(id.into())]
    }

    /// A warning toast about a hook's update.
    fn warn(&mut self, message: String) -> Vec<Effect> {
        let notice = Notice {
            message,
            level: Level::Warning,
        };
        self.notices.push(notice.clone());
        vec![Effect::Notify(notice)]
    }

    fn widget_mut(&mut self, id: &str) -> Option<&mut Widget> {
        fn find<'a>(ws: &'a mut [Widget], id: &str) -> Option<&'a mut Widget> {
            for w in ws {
                if w.id == id {
                    return Some(w);
                }
                if let Some(found) = find(&mut w.children, id) {
                    return Some(found);
                }
            }
            None
        }
        find(&mut self.app.widgets, id)
    }

    /// Whether a widget's content comes from the shared data (no data,
    /// `--from` or source of its own or from an ancestor).
    fn follows_shared_data(&self, w: &Widget) -> bool {
        if !w.kind.shows_data() || w.data.is_some() || w.from.is_some() {
            return false;
        }
        if matches!(w.kind, Kind::Preview { .. }) {
            return false;
        }
        let ancestors = self.ancestors.get(&w.id).cloned().unwrap_or_default();
        !ancestors
            .iter()
            .any(|a| self.widget(a).is_some_and(|a| a.data.is_some()))
    }

    /// What a widget's content is computed from: its `--from` widget's
    /// current value, the first selectable widget for a preview, or its data.
    fn input_for(&self, w: &Widget) -> Value {
        if let Some(from) = &w.from {
            return self.current_of(from);
        }
        if matches!(w.kind, Kind::Preview { .. })
            && w.data.is_none()
            && let Some(src) = self.default_preview_source(&w.id)
        {
            return self.current_of(&src);
        }
        self.base_data(w)
    }

    fn base_data(&self, w: &Widget) -> Value {
        self.data_owner(w)
            .and_then(|owner| owner.data.clone())
            .unwrap_or_else(|| self.data.clone())
    }

    /// The widget whose own data `w` shows: itself, or its nearest ancestor
    /// with data. `None` when it shows the shared data.
    fn data_owner<'a>(&'a self, w: &'a Widget) -> Option<&'a Widget> {
        if w.data.is_some() {
            return Some(w);
        }
        self.ancestors
            .get(&w.id)?
            .iter()
            .rev()
            .filter_map(|a| self.widget(a))
            .find(|a| a.data.is_some())
    }

    /// The first table, tree or list in the window, which a preview without
    /// `--from` follows.
    fn default_preview_source(&self, preview: &str) -> Option<String> {
        self.app
            .iter()
            .into_iter()
            .find(|w| {
                w.id != preview && matches!(w.kind, Kind::Table(_) | Kind::Tree(_) | Kind::List(_))
            })
            .map(|w| w.id.clone())
    }

    /// A widget's current value as another widget sees it through `--from`:
    /// the highlighted row of a selectable widget, else its value.
    fn current_of(&self, id: &str) -> Value {
        let span = Span::unknown();
        let Some(w) = self.widget(id) else {
            return Value::nothing(span);
        };
        match &w.kind {
            Kind::Tree(_) => {
                let path = self.selection(id).path;
                self.tree(id)
                    .iter()
                    .find_map(|n| n.find(path.as_deref().unwrap_or("")))
                    .map(|n| n.value.clone())
                    .unwrap_or_else(|| Value::nothing(span))
            }
            k if k.is_selectable() => {
                let rows = self.rows(id);
                self.selection(id)
                    .highlight
                    .and_then(|i| rows.get(i).cloned())
                    .unwrap_or_else(|| Value::nothing(span))
            }
            _ => self
                .values
                .get(id)
                .cloned()
                .or_else(|| self.resolved.get(id).map(|r| r.value.clone()))
                .unwrap_or_else(|| Value::nothing(span)),
        }
    }

    /// Recompute what `id` shows. A source closure becomes an effect.
    fn resolve(&mut self, id: &str) -> Vec<Effect> {
        let Some(w) = self.widget(id).cloned() else {
            return Vec::new();
        };
        if !w.kind.shows_data() {
            return Vec::new();
        }
        let input = self.input_for(&w);
        if let Some(closure) = &w.source {
            let generation = {
                let g = self.generations.entry(id.into()).or_insert(0);
                *g += 1;
                *g
            };
            let previous = self
                .resolved
                .get(id)
                .map(|r| r.value.clone())
                .unwrap_or_else(|| Value::nothing(Span::unknown()));
            self.resolved.insert(
                id.into(),
                Resolved {
                    value: previous,
                    pending: true,
                    error: None,
                },
            );
            return vec![Effect::Source {
                id: id.into(),
                generation,
                closure: closure.clone(),
                input,
            }];
        }
        let value = self.default_content(&w, input);
        self.set_resolved(
            id,
            Resolved {
                value,
                pending: false,
                error: None,
            },
        )
    }

    /// Content without a source closure.
    fn default_content(&self, w: &Widget, input: Value) -> Value {
        let span = Span::unknown();
        let from_something = w.from.is_some() || w.data.is_some();
        match &w.kind {
            Kind::Label(opts) => match (&opts.text, from_something) {
                (Some(text), false) => Value::string(text.clone(), span),
                _ => input,
            },
            Kind::Markdown { text } => match (text, from_something) {
                (Some(text), false) => Value::string(text.clone(), span),
                _ => input,
            },
            Kind::Image { path } => match (path, from_something) {
                (Some(p), false) => Value::string(p.clone(), span),
                _ => text::path_of(&input)
                    .map(|p| Value::string(p, span))
                    .unwrap_or(input),
            },
            Kind::Preview { max_bytes, .. } => Value::string(
                text::preview_text(&input, &self.cwd, *max_bytes, &self.config),
                span,
            ),
            _ => input,
        }
    }

    fn set_resolved(&mut self, id: &str, resolved: Resolved) -> Vec<Effect> {
        let progress = matches!(
            self.widget(id).map(|w| &w.kind),
            Some(Kind::Progress { .. })
        );
        if progress && let Ok(n) = resolved.value.as_float() {
            self.values
                .insert(id.into(), Value::float(n, Span::unknown()));
        }
        if let Some(Kind::Image { .. }) = self.widget(id).map(|w| &w.kind)
            && let Ok(path) = resolved.value.coerce_string()
        {
            self.values
                .insert(id.into(), Value::string(path, Span::unknown()));
        }
        self.resolved.insert(id.into(), resolved);
        *self.revisions.entry(id.into()).or_insert(0) += 1;
        self.clamp_selection(id);
        self.resolve_dependents(id)
    }

    /// Keep a highlight inside the rows; highlight the first row of a
    /// table, tree or list that has none yet.
    fn clamp_selection(&mut self, id: &str) {
        let Some(w) = self.widget(id).cloned() else {
            return;
        };
        if !w.kind.is_selectable() || matches!(w.kind, Kind::Tree(_)) {
            if let Kind::Tree(_) = w.kind {
                let first = self.tree(id).first().map(|n| n.path.clone());
                let sel = self.selection.entry(id.into()).or_default();
                if sel.path.is_none() {
                    sel.path = first;
                }
            }
            return;
        }
        let len = self.rows(id).len();
        let initial = match &w.kind {
            Kind::Select(o) | Kind::Radio(o) | Kind::List(o) => o.selected,
            _ => None,
        };
        let auto_first = matches!(w.kind, Kind::Table(_) | Kind::List(_));
        let sel = self.selection.entry(id.into()).or_default();
        sel.highlight = match sel.highlight {
            Some(i) if i < len => Some(i),
            Some(_) if len > 0 => Some(len - 1),
            Some(_) => None,
            None => {
                initial
                    .filter(|i| *i < len)
                    .or(if auto_first && len > 0 { Some(0) } else { None })
            }
        };
        sel.checked.retain(|i| *i < len);
        if matches!(w.kind, Kind::Select(_) | Kind::Radio(_)) {
            let value = self.selection_of(&w);
            self.values.insert(id.into(), value);
        }
    }

    /// The widgets that read `id` through `--from`, or follow it as a
    /// preview without one.
    pub fn dependents(&self, id: &str) -> Vec<String> {
        self.app
            .iter()
            .into_iter()
            .filter(|w| {
                w.id != id
                    && (w.from.as_deref() == Some(id)
                        || (w.from.is_none()
                            && w.data.is_none()
                            && matches!(w.kind, Kind::Preview { .. })
                            && self.default_preview_source(&w.id).as_deref() == Some(id)))
            })
            .map(|w| w.id.clone())
            .collect()
    }

    /// Re-resolve every widget that reads `id` through `--from` (or follows
    /// it as a preview), and the widgets that read those, and so on.
    fn resolve_dependents(&mut self, id: &str) -> Vec<Effect> {
        let mut effects = Vec::new();
        for d in self.dependents(id) {
            effects.extend(self.resolve(&d));
        }
        effects
    }

    fn searches_for(&self, id: &str) -> Vec<(String, super::widget::SearchOptions)> {
        self.app
            .iter()
            .into_iter()
            .filter_map(|w| match &w.kind {
                Kind::Search(opts) => {
                    let applies = match &opts.targets {
                        Some(t) => t.iter().any(|t| t == id),
                        None => true,
                    };
                    let query = self
                        .values
                        .get(&w.id)
                        .and_then(|v| v.as_str().ok())
                        .unwrap_or("")
                        .to_string();
                    (applies && !query.is_empty()).then(|| (query, opts.clone()))
                }
                _ => None,
            })
            .collect()
    }

    fn row_matches(&self, row: &Value, query: &str, opts: &super::widget::SearchOptions) -> bool {
        let haystack = match (row, &opts.columns) {
            (Value::Record { val, .. }, Some(cols)) => cols
                .iter()
                .filter_map(|c| val.get(c))
                .map(|v| text::cell_text(v, &self.config))
                .collect::<Vec<_>>()
                .join(" "),
            (Value::Record { val, .. }, None) => val
                .values()
                .map(|v| text::cell_text(v, &self.config))
                .collect::<Vec<_>>()
                .join(" "),
            (other, _) => text::cell_text(other, &self.config),
        };
        if opts.case_sensitive {
            haystack.contains(query)
        } else {
            haystack.to_lowercase().contains(&query.to_lowercase())
        }
    }

    /// A search changed: its targets redraw, and a table or list whose
    /// highlighted row the search now hides highlights its first visible
    /// row instead, so submitting never picks a row nobody can see.
    fn bump_search_targets(&mut self, search: &str) -> Vec<Effect> {
        let targets: Vec<String> = match self.widget(search).map(|w| &w.kind) {
            Some(Kind::Search(opts)) => match &opts.targets {
                Some(t) => t.clone(),
                None => self
                    .app
                    .iter()
                    .into_iter()
                    .filter(|w| w.kind.is_filterable())
                    .map(|w| w.id.clone())
                    .collect(),
            },
            _ => return Vec::new(),
        };
        let mut effects = Vec::new();
        for t in targets {
            *self.revisions.entry(t.clone()).or_insert(0) += 1;
            let indexed = matches!(
                self.widget(&t).map(|w| &w.kind),
                Some(Kind::Table(_) | Kind::List(_))
            );
            let Some(highlight) = self.selection(&t).highlight else {
                continue;
            };
            if !indexed {
                continue;
            }
            let visible = self.visible(&t);
            if visible.contains(&highlight) {
                continue;
            }
            self.selection.entry(t.clone()).or_default().highlight = visible.first().copied();
            effects.extend(self.highlight_changed(&t));
        }
        effects
    }

    /// What `values.<id>` holds in the state record, or `None` for widgets
    /// that have no value (buttons, containers, previews).
    fn widget_value(&self, w: &Widget) -> Option<Value> {
        let span = Span::unknown();
        match &w.kind {
            Kind::TextBox(_)
            | Kind::Search(_)
            | Kind::Checkbox { .. }
            | Kind::Switch { .. }
            | Kind::Slider(_)
            | Kind::Select(_)
            | Kind::Radio(_)
            | Kind::Image { .. } => self.values.get(&w.id).cloned(),
            Kind::Progress { .. } => Some(Value::float(self.progress(&w.id), span)),
            Kind::Log { .. } => Some(Value::list(self.rows(&w.id), span)),
            Kind::Label(_) | Kind::Markdown { .. } => Some(Value::string(self.text(&w.id), span)),
            Kind::Table(_) | Kind::List(_) => Some(self.list_value(w)),
            Kind::Tree(_) => {
                let path = self.selection(&w.id).path;
                let mut rec = Record::new();
                rec.push(
                    "path",
                    path.clone()
                        .map(|p| Value::string(p, span))
                        .unwrap_or_else(|| Value::nothing(span)),
                );
                rec.push("value", self.current_of(&w.id));
                Some(Value::record(rec, span))
            }
            Kind::Tab { .. } => {
                let bar = self.tab_group_of(&w.id);
                Some(Value::bool(
                    self.tab_index(&w.id) == Some(self.page(&bar)),
                    span,
                ))
            }
            _ => None,
        }
    }

    /// `{index, row, checked?}` for a table or list.
    fn list_value(&self, w: &Widget) -> Value {
        let span = Span::unknown();
        let rows = self.rows(&w.id);
        let sel = self.selection(&w.id);
        let mut rec = Record::new();
        rec.push(
            "index",
            sel.highlight
                .map(|i| Value::int(i as i64, span))
                .unwrap_or_else(|| Value::nothing(span)),
        );
        rec.push(
            "row",
            sel.highlight
                .and_then(|i| rows.get(i).cloned())
                .unwrap_or_else(|| Value::nothing(span)),
        );
        let multi = match &w.kind {
            Kind::Table(o) => o.multi,
            Kind::List(o) => o.multi,
            _ => false,
        };
        if multi {
            rec.push(
                "checked",
                Value::list(
                    sel.checked
                        .iter()
                        .filter_map(|i| rows.get(*i).cloned())
                        .collect(),
                    span,
                ),
            );
        }
        Value::record(rec, span)
    }

    /// The selection a widget reports as `selected`: the highlighted row
    /// (or its index with `--index`), the checked rows with `--multi`.
    fn selection_of(&self, w: &Widget) -> Value {
        let span = Span::unknown();
        let rows = self.rows(&w.id);
        let sel = self.selection(&w.id);
        let (multi, index) = match &w.kind {
            Kind::Table(o) => (o.multi, o.index),
            Kind::List(o) | Kind::Select(o) | Kind::Radio(o) => (o.multi, o.index),
            Kind::Tree(_) => return self.current_of(&w.id),
            _ => return self.current_of(&w.id),
        };
        if multi && !sel.checked.is_empty() {
            return Value::list(
                sel.checked
                    .iter()
                    .filter_map(|i| {
                        if index {
                            Some(Value::int(*i as i64, span))
                        } else {
                            rows.get(*i).cloned()
                        }
                    })
                    .collect(),
                span,
            );
        }
        match sel.highlight {
            Some(i) if index => Value::int(i as i64, span),
            Some(i) => rows.get(i).cloned().unwrap_or_else(|| Value::nothing(span)),
            None => Value::nothing(span),
        }
    }

    /// `selected` while running: the selection of the selectable widget used
    /// last, else of the first one.
    fn selected_value(&self) -> Value {
        let id = self.last_selectable.clone().or_else(|| {
            self.app
                .iter()
                .into_iter()
                .find(|w| w.kind.is_selectable())
                .map(|w| w.id.clone())
        });
        id.and_then(|id| self.widget(&id).map(|w| self.selection_of(w)))
            .unwrap_or_else(|| Value::nothing(Span::unknown()))
    }

    /// The id of the first tab in the run of neighbouring tabs `tab` is in.
    pub fn tab_group_of(&self, tab: &str) -> String {
        let siblings = self.siblings_of(tab);
        let Some(pos) = siblings.iter().position(|w| w.id == tab) else {
            return tab.to_string();
        };
        let mut start = pos;
        while start > 0 && matches!(siblings[start - 1].kind, Kind::Tab { .. }) {
            start -= 1;
        }
        siblings[start].id.clone()
    }

    /// Position of `tab` within its tab bar.
    fn tab_index(&self, tab: &str) -> Option<usize> {
        let first = self.tab_group_of(tab);
        let siblings = self.siblings_of(tab);
        let start = siblings.iter().position(|w| w.id == first)?;
        let pos = siblings.iter().position(|w| w.id == tab)?;
        Some(pos - start)
    }

    fn siblings_of(&self, id: &str) -> Vec<Widget> {
        let parent = self.ancestors.get(id).and_then(|a| a.last().cloned());
        match parent {
            Some(p) => self
                .widget(&p)
                .map(|p| p.children.clone())
                .unwrap_or_default(),
            None => self.app.widgets.clone(),
        }
    }

    /// The item at `path` (indexes from the bar down) in menu `menu`.
    pub fn menu_item(&self, menu: &str, path: &[usize]) -> Option<super::widget::MenuItem> {
        let Some(Widget {
            kind: Kind::Menu { items },
            ..
        }) = self.widget(menu)
        else {
            return None;
        };
        let (first, rest) = path.split_first()?;
        let mut item = items.get(*first)?;
        for i in rest {
            item = item.items.get(*i)?;
        }
        Some(item.clone())
    }

    fn menu_hook_for_key(&self, chord: &str) -> Option<Closure> {
        fn find(items: &[super::widget::MenuItem], chord: &str) -> Option<Closure> {
            items.iter().find_map(|i| {
                if i.key.as_deref().map(normalize_chord).as_deref() == Some(chord) {
                    i.action.clone()
                } else {
                    find(&i.items, chord)
                }
            })
        }
        self.app.iter().into_iter().find_map(|w| match &w.kind {
            Kind::Menu { items } => find(items, chord),
            _ => None,
        })
    }
}

/// Initial `values` entry for an input.
fn initial_value(kind: &Kind) -> Option<Value> {
    let span = Span::unknown();
    match kind {
        Kind::TextBox(o) => Some(Value::string(o.value.clone(), span)),
        Kind::Search(_) => Some(Value::string("", span)),
        Kind::Checkbox { checked, .. } | Kind::Switch { checked, .. } => {
            Some(Value::bool(*checked, span))
        }
        Kind::Slider(o) => Some(slider_value(o.value, o.ints)),
        Kind::Progress { value, .. } => value.map(|v| Value::float(v, span)),
        _ => None,
    }
}

pub fn slider_value(n: f64, ints: bool) -> Value {
    if ints {
        Value::int(n.round() as i64, Span::unknown())
    } else {
        Value::float(n, Span::unknown())
    }
}

/// Lowercase, `+` and `-` both accepted, modifiers sorted, aliases folded:
/// `Ctrl+S`, `ctrl-s` and `control-s` are the same chord.
pub fn normalize_chord(chord: &str) -> String {
    let lower = chord.trim().to_ascii_lowercase();
    let parts: Vec<&str> = if lower.len() > 1 {
        lower.split(['+', '-']).filter(|p| !p.is_empty()).collect()
    } else {
        vec![lower.as_str()]
    };
    let Some((key, mods)) = parts.split_last() else {
        return lower;
    };
    let mut mods: Vec<&str> = mods
        .iter()
        .map(|m| match *m {
            "control" => "ctrl",
            "command" | "super" | "meta" | "win" => "cmd",
            "option" => "alt",
            other => other,
        })
        .collect();
    mods.sort_unstable();
    mods.dedup();
    let key = match *key {
        "esc" => "escape",
        "return" => "enter",
        "del" => "delete",
        other => other,
    };
    let mut out = mods.join("-");
    if !out.is_empty() {
        out.push('-');
    }
    out.push_str(key);
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use nu_protocol::{Config, Record, Value};

    use super::{Event, Session, normalize_chord};
    use crate::model::theme::ThemeChoice;
    use crate::model::widget::{ChoiceOptions, Kind, TableOptions};
    use crate::model::{GuiApp, Widget};

    fn table_session() -> Session {
        let mut app = GuiApp::new();
        app.push(Widget::new(
            "t".into(),
            false,
            Kind::Table(TableOptions {
                multi: true,
                ..TableOptions::default()
            }),
        ));
        app.data = Value::test_list(vec![Value::test_int(1), Value::test_int(2)]);
        let mut session = Session::new(app, PathBuf::from("."), Arc::new(Config::default()), None);
        let _ = session.start();
        session
    }

    #[test]
    fn a_hook_can_change_the_theme() {
        let mut s = table_session();
        assert_eq!(s.theme(), None);
        let mut update = Record::new();
        update.push("action", Value::test_string("update"));
        update.push("theme", Value::test_string("dark"));
        let effects = s.hook_done(Ok(Value::test_record(update)));
        assert!(matches!(
            effects.as_slice(),
            [super::Effect::Theme(ThemeChoice::Dark)]
        ));
        assert_eq!(s.theme(), Some(ThemeChoice::Dark));
    }

    #[test]
    fn only_rows_straight_from_a_pipeline_have_its_path_columns() {
        let table = |id: &str| Widget::new(id.into(), false, Kind::Table(TableOptions::default()));
        let mut app = GuiApp::new();
        app.push(table("shared"));
        let mut piped = table("piped");
        piped.set_data(Value::test_list(vec![]), vec!["path".into()]);
        app.push(piped);
        let mut given = table("given");
        given.set_data(Value::test_list(vec![]), Vec::new());
        app.push(given);
        let mut follows = table("follows");
        follows.from = Some("shared".into());
        app.push(follows);
        let items = ChoiceOptions {
            items: Some(vec![Value::test_string("a.rs")]),
            ..ChoiceOptions::default()
        };
        app.push(Widget::new("items".into(), false, Kind::List(items)));
        app.data = Value::test_list(vec![]);
        app.path_columns = vec!["name".into()];
        let mut s = Session::new(app, PathBuf::from("."), Arc::new(Config::default()), None);
        let _ = s.start();

        assert_eq!(s.path_columns("shared"), ["name"]);
        assert_eq!(s.path_columns("piped"), ["path"]);
        assert!(s.path_columns("given").is_empty(), "--data has no metadata");
        assert!(s.path_columns("follows").is_empty());
        assert!(
            s.path_columns("items").is_empty(),
            "--items has no metadata"
        );

        let mut values = Record::new();
        values.push("piped", Value::test_list(vec![]));
        let mut update = Record::new();
        update.push("action", Value::test_string("update"));
        update.push("values", Value::test_record(values));
        let _ = s.hook_done(Ok(Value::test_record(update)));
        assert!(s.path_columns("piped").is_empty(), "a hook's rows");
        let _ = s.hook_done(Ok(Value::test_list(vec![])));
        assert!(s.path_columns("shared").is_empty(), "a hook's shared data");
    }

    #[test]
    fn checking_a_row_tells_the_view_without_reloading_rows() {
        let mut s = table_session();
        let (rows, values) = (s.revision("t"), s.value_revision("t"));
        let _ = s.handle(Event::Check("t".into(), 1, true));
        assert!(s.selection("t").checked.contains(&1));
        assert_eq!(
            s.revision("t"),
            rows,
            "rows must not reload, or a sort is lost"
        );
        assert!(s.value_revision("t") > values);
        let _ = s.handle(Event::Check("t".into(), 1, false));
        assert!(s.selection("t").checked.is_empty());
    }

    #[test]
    fn chords_normalize() {
        assert_eq!(normalize_chord("Ctrl+S"), "ctrl-s");
        assert_eq!(normalize_chord("shift-control-x"), "ctrl-shift-x");
        assert_eq!(normalize_chord("Command-Option-k"), "alt-cmd-k");
        assert_eq!(normalize_chord("esc"), "escape");
        assert_eq!(normalize_chord("f5"), "f5");
    }
}
