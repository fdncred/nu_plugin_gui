//! One window: draws a [`Session`] and turns user input into its events.
//!
//! Controls that GPUI keeps state for (text fields, dropdowns, sliders,
//! tables, lists, trees) get an entity when the window opens. The session
//! is the source of truth; each render pushes changes a hook made into
//! those entities (tracked by the session's revision counters), and their
//! events flow back as session [`Event`]s.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::base::actions::Confirm;
use gpui::component::button::{Button, ButtonVariants as _};
use gpui::component::chart::{AreaChart, BarChart, LineChart, PieChart};
use gpui::component::checkbox::Checkbox;
use gpui::component::form::{field, v_form};
use gpui::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui::component::list::{List, ListEvent, ListItem, ListState};
use gpui::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui::component::notification::Notification;
use gpui::component::progress::Progress;
use gpui::component::radio::RadioGroup;
use gpui::component::scroll::ScrollableElement as _;
use gpui::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui::component::separator::Separator;
use gpui::component::slider::{Slider, SliderEvent, SliderState};
use gpui::component::spinner::Spinner;
use gpui::component::switch::Switch;
use gpui::component::tab::{Tab, TabBar};
use gpui::component::table::{DataTable, TableEvent, TableState};
use gpui::component::text::{TextView, TextViewState};
use gpui::component::tree::{TreeItem, TreeState, tree};
use gpui::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, StyledExt as _, Theme,
    WindowExt as _, h_flex, h_resizable, resizable_panel, v_flex, v_resizable,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement, IntoElement, KeyDownEvent, KeybindingKeystroke, Keystroke, MouseDownEvent,
    ObjectFit, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled, StyledImage as _, StyledText, Subscription, Task, Window, div, img, px, relative,
};
use nu_protocol::{Span, Value};

use super::controls::{ItemsDelegate, OnCheck, Rows, RowsDelegate};
use super::style;
use crate::model::Session;
use crate::model::hooks::Level;
use crate::model::ls_colors::NameStyles;
use crate::model::paint::{Painted, Spans, Style as TermStyle};
use crate::model::session::{Effect, Event, slider_value};
use crate::model::size::Size;
use crate::model::text;
use crate::model::tree::TreeNode;
use crate::model::widget::{ChartKind, Kind, LabelPlacement, MenuItem, Variant, Widget};
use crate::model::{ansi, syntax};
use crate::runtime::{CallError, CallRequest, Launch, WindowSettings};

/// Key context of the window, for key bindings.
const KEY_CONTEXT: &str = "NuGui";

/// How long a hook runs before the window says it is working. Most hooks
/// finish well inside it, and a popup that flashes is worse than none.
const BUSY_DELAY: Duration = Duration::from_millis(300);

/// GPUI state for one control.
enum Control {
    Input(Entity<InputState>),
    Textarea(Entity<TextareaState>),
    Select(Entity<SelectState<SearchableVec<String>>>),
    Slider(Entity<SliderState>),
    Table(Entity<TableState<RowsDelegate>>),
    List(Entity<ListState<ItemsDelegate>>),
    Tree(Entity<TreeState>, TreeColors),
    Log(ScrollHandle),
    /// Parsed Markdown. The state parses in the background and keeps the
    /// parsed document across renders; new text from a hook reparses it.
    Markdown(Entity<TextViewState>),
}

struct Slot {
    control: Control,
    /// The session revisions last pushed into the control.
    revision: u64,
    value_revision: u64,
}

/// How a tree's labels are colored. The tree draws its rows from a closure,
/// so the colors are shared with it.
#[derive(Clone)]
enum TreeColors {
    /// A `--walk` tree's nodes are files, in their `LS_COLORS`.
    Files(Rc<RefCell<NameStyles>>),
    /// A data tree's `key: value` labels, with the value in its type's
    /// `color_config` color: by node path, where the value starts and its
    /// style. Filled when the tree's data changes.
    Values(Rc<RefCell<HashMap<SharedString, (usize, TermStyle)>>>),
    Plain,
}

impl TreeColors {
    /// Where the label of the node with `path` is colored from, and how.
    fn of(&self, path: &SharedString) -> Option<(usize, TermStyle)> {
        match self {
            TreeColors::Files(names) => names.borrow_mut().style(path, None).map(|s| (0, s)),
            TreeColors::Values(values) => values.borrow().get(path).copied(),
            TreeColors::Plain => None,
        }
    }
}

/// Hooks the user started that haven't finished, for the busy popup.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct HookCount(usize);

impl HookCount {
    /// Count a hook that started. `true` when it is the only one running,
    /// so the wait before the busy popup starts now.
    fn start(&mut self) -> bool {
        self.0 += 1;
        self.0 == 1
    }

    /// Count a hook that finished. `true` when none are left running.
    fn finish(&mut self) -> bool {
        self.0 = self.0.saturating_sub(1);
        self.0 == 0
    }

    fn any(self) -> bool {
        self.0 > 0
    }
}

/// Which session callback a closure result goes to.
enum Pending {
    /// `busy`: a one-off action started it (a click, Enter, a key bind, a
    /// menu item), so the window says when it runs long. Hooks that run per
    /// keystroke, drag step or tick, `--refresh` ones included, stay quiet.
    Hook {
        busy: bool,
    },
    Source {
        id: String,
        generation: u64,
    },
}

/// What a session revision and theme a [`PaintedText`] was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaintKey {
    revision: u64,
    value_revision: u64,
    dark: bool,
}

/// A preview's text with its colors, kept until the text or theme changes.
#[derive(Clone)]
struct PaintedText {
    key: PaintKey,
    text: SharedString,
    highlights: Rc<[(Range<usize>, HighlightStyle)]>,
    /// `1` to the number of lines, one a line, for `--line-numbers`; `None`
    /// without it.
    gutter: Option<SharedString>,
}

impl PaintedText {
    /// `text` drawn plain, with a gutter when `numbered`.
    fn plain(key: PaintKey, text: String, numbered: bool) -> Self {
        Self {
            key,
            gutter: numbered.then(|| line_numbers(&text)),
            text: text.into(),
            highlights: Rc::new([]),
        }
    }

    /// Text that came with its colors (ANSI escapes).
    fn colored(key: PaintKey, painted: Painted, numbered: bool, theme: &Theme) -> Self {
        let (text, spans) = painted.into_parts();
        let mut colored = Self::plain(key, text, numbered);
        colored.paint(None, &spans, theme);
        colored
    }

    /// Take colors that arrived for this text: `spans` over `text`, or over
    /// the text already shown when `text` is `None`. The gutter is rebuilt
    /// only when the colored text differs from what is shown.
    fn paint(&mut self, text: Option<String>, spans: &Spans, theme: &Theme) {
        if let Some(text) = text
            && self.text.as_ref() != text.as_str()
        {
            *self = Self::plain(self.key, text, self.gutter.is_some());
        }
        self.highlights = style::highlights(spans, theme).into();
    }

    fn styled(&self) -> StyledText {
        StyledText::new(self.text.clone()).with_highlights(self.highlights.iter().cloned())
    }
}

/// The numbers of `text`'s lines, one a line, as a gutter beside it.
fn line_numbers(text: &str) -> SharedString {
    use std::fmt::Write as _;
    let lines = text.lines().count().max(1);
    // Each number takes its digits and a newline.
    let mut gutter = String::with_capacity(lines * (lines.ilog10() as usize + 2));
    for n in 1..=lines {
        if n > 1 {
            gutter.push('\n');
        }
        let _ = write!(gutter, "{n}");
    }
    gutter.into()
}

pub struct GuiWindow {
    session: Session,
    settings: WindowSettings,
    calls: mpsc::Sender<CallRequest>,
    controls: HashMap<String, Slot>,
    focus: FocusHandle,
    /// Parsed `gui bind` and menu chords, with the chord text the session knows.
    chords: Vec<(KeybindingKeystroke, String)>,
    /// `gui run` already has its result.
    done: bool,
    /// gpui-component's list confirms on a single click as well as on Enter.
    /// These tell the two apart: `list_enter` is set when Enter dispatches
    /// the list's `Confirm` action, and `list_clicks` holds the click count
    /// of the last mouse press on a list. Only Enter and double-clicks submit.
    list_enter: bool,
    list_clicks: usize,
    /// Colored preview text by widget id, and the highlighting under way
    /// for each. Replacing a task drops it, so a preview that moved on to
    /// another file stops waiting for the old one.
    painted: HashMap<String, PaintedText>,
    painting: HashMap<String, Task<()>>,
    /// Hooks the user started that haven't finished. The busy popup shows
    /// once one has run for [`BUSY_DELAY`].
    hooks_running: HookCount,
    busy: bool,
    busy_timer: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl GuiWindow {
    pub fn new(launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Launch {
            mut session,
            settings,
            calls,
            ..
        } = launch;
        let start = session.start();
        let focus = cx.focus_handle();
        let mut this = Self {
            session,
            settings,
            calls,
            controls: HashMap::new(),
            focus,
            chords: Vec::new(),
            done: false,
            list_enter: false,
            list_clicks: 0,
            painted: HashMap::new(),
            painting: HashMap::new(),
            hooks_running: HookCount::default(),
            busy: false,
            busy_timer: None,
            _subscriptions: Vec::new(),
        };
        this.chords = this.parse_chords(cx);
        this.build_controls(window, cx);

        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_window, cx| {
            let _ = weak.update(cx, |this, _cx| {
                let _ = this.session.handle(Event::Close);
                this.send_done();
            });
            true
        });

        if let Some(refresh) = this.settings.refresh {
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(refresh).await;
                    let alive = this.update_in(cx, |this, window, cx| {
                        this.dispatch(Event::Refresh, window, cx);
                        !this.done
                    });
                    if !matches!(alive, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }

        if let Some(path) = this.settings.snapshot.clone() {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(2500))
                    .await;
                // `render_to_image` paints the last frame GPUI drew. A window
                // that isn't in front may not have drawn since it opened, so
                // draw one from the current state first. This runs outside
                // the view's own update, because drawing renders the view.
                let image = cx.update(|window, cx| {
                    window.draw(cx).clear(cx);
                    window.render_to_image()
                });
                match image {
                    Ok(Ok(image)) => {
                        if let Err(err) = image.save(&path) {
                            eprintln!("gui run --snapshot: {err}");
                        }
                    }
                    Ok(Err(err)) => eprintln!("gui run --snapshot: {err:#}"),
                    Err(err) => eprintln!("gui run --snapshot: {err:#}"),
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    let _ = this.session.handle(Event::Close);
                    this.finish(window, cx);
                });
            })
            .detach();
        }

        // Keys reach the window's handler only with focus inside it.
        window.focus(&this.focus, cx);
        if let Some(id) = this.session.focused.clone() {
            match this.controls.get(&id).map(|s| &s.control) {
                Some(Control::Input(state)) => state.update(cx, |s, cx| s.focus(window, cx)),
                Some(Control::Textarea(state)) => state.update(cx, |s, cx| s.focus(window, cx)),
                _ => {}
            }
        }
        this.run_effects(start, false, window, cx);
        this
    }

    /// Ctrl-C in the shell: finish as if the user had closed the window.
    /// The caller then removes the window.
    pub fn close_from_shell(&mut self) {
        let _ = self.session.handle(Event::Close);
        self.send_done();
    }

    // -----------------------------------------------------------------
    // Events and effects
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        // Only a one-off action says the window is busy. Typing, a slider
        // drag or arrowing through rows runs a hook per step, and a popup
        // flashing over each would get in the way of the next.
        let busy = matches!(
            event,
            Event::Click(_) | Event::Submit(_) | Event::Key(_) | Event::Menu(..) | Event::Check(..)
        );
        let effects = self.session.handle(event);
        self.run_effects(effects, busy, window, cx);
        cx.notify();
    }

    /// Carry out the session's effects. `busy`: hooks among them were
    /// started by the user (see [`Pending::Hook`]).
    fn run_effects(
        &mut self,
        effects: Vec<Effect>,
        busy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                Effect::Hook { closure, input } => {
                    self.eval(closure, input, Pending::Hook { busy }, window, cx)
                }
                Effect::Source {
                    id,
                    generation,
                    closure,
                    input,
                } => self.eval(
                    closure,
                    input,
                    Pending::Source { id, generation },
                    window,
                    cx,
                ),
                Effect::Notify(notice) => {
                    let message = notice.message.clone();
                    let note = match notice.level {
                        Level::Info => Notification::info(message),
                        Level::Success => Notification::success(message),
                        Level::Warning => Notification::warning(message),
                        Level::Error => Notification::error(message),
                    };
                    window.push_notification(note, cx);
                }
                Effect::Title(title) => window.set_window_title(&title),
                Effect::Close => self.finish(window, cx),
            }
        }
    }

    /// Ask the `gui run` call thread to evaluate a closure, and feed the
    /// result back to the session when it arrives.
    fn eval(
        &mut self,
        closure: nu_protocol::engine::Closure,
        input: Value,
        pending: Pending,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (reply, result) = oneshot::channel();
        if self
            .calls
            .send(CallRequest::Eval {
                closure,
                input,
                reply,
            })
            .is_err()
        {
            return;
        }
        if let Pending::Hook { busy: true } = pending {
            self.hook_started(cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            // The session shows an error as its message.
            let result = result
                .await
                .unwrap_or(Err(CallError::Gone))
                .map_err(|err| err.to_string());
            let _ = this.update_in(cx, |this, window, cx| {
                match pending {
                    Pending::Hook { busy } => {
                        let effects = this.session.hook_done(result);
                        // A hook it leads to starts before this one counts
                        // as finished, so the busy popup stays up between.
                        this.run_effects(effects, busy, window, cx);
                        if busy {
                            this.hook_finished();
                        }
                    }
                    Pending::Source { id, generation } => {
                        let effects = this.session.source_done(&id, generation, result);
                        this.run_effects(effects, false, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Count a hook the user started, and show the busy popup if hooks are
    /// still running after [`BUSY_DELAY`].
    fn hook_started(&mut self, cx: &mut Context<Self>) {
        if self.hooks_running.start() {
            self.busy_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(BUSY_DELAY).await;
                let _ = this.update(cx, |this, cx| {
                    if this.hooks_running.any() {
                        this.busy = true;
                        cx.notify();
                    }
                });
            }));
        }
    }

    fn hook_finished(&mut self) {
        if self.hooks_running.finish() {
            self.busy = false;
            self.busy_timer = None;
        }
    }

    fn send_done(&mut self) {
        if !self.done {
            self.done = true;
            let _ = self.calls.send(CallRequest::Done(self.session.result()));
        }
    }

    fn finish(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        self.send_done();
        window.remove_window();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let chord = self
            .chords
            .iter()
            .find(|(k, _)| event.keystroke.should_match(k))
            .map(|(_, c)| c.clone());
        if let Some(chord) = chord {
            cx.stop_propagation();
            self.dispatch(Event::Key(chord), window, cx);
            return;
        }
        // Close the window with the platform shortcut unless a bind took it.
        let m = &event.keystroke.modifiers;
        let close = event.keystroke.key == "w"
            && !m.shift
            && !m.alt
            && if cfg!(target_os = "macos") {
                m.platform && !m.control
            } else {
                m.control && !m.platform
            };
        if close {
            cx.stop_propagation();
            self.dispatch(Event::Close, window, cx);
        }
    }

    /// Chords from `gui bind` and menu items, parsed for matching.
    fn parse_chords(&self, cx: &App) -> Vec<(KeybindingKeystroke, String)> {
        fn menu_keys(items: &[MenuItem], out: &mut Vec<String>) {
            for item in items {
                if let Some(key) = &item.key {
                    out.push(key.clone());
                }
                menu_keys(&item.items, out);
            }
        }
        let mut chords: Vec<String> = self
            .session
            .app
            .binds
            .iter()
            .map(|b| b.chord.clone())
            .collect();
        for w in self.session.app.iter() {
            if let Kind::Menu { items } = &w.kind {
                menu_keys(items, &mut chords);
            }
        }
        let os = cx.platform_info().os;
        chords
            .into_iter()
            .filter_map(|chord| {
                let normalized = crate::model::session::normalize_chord(&chord);
                Keystroke::parse_with_os(&normalized, os)
                    .ok()
                    .map(|k| (KeybindingKeystroke::from_keystroke(k), chord))
            })
            .collect()
    }

    // -----------------------------------------------------------------
    // Controls
    // -----------------------------------------------------------------

    fn build_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let widgets: Vec<Widget> = self.session.app.iter().into_iter().cloned().collect();
        for w in widgets {
            let id = w.id.clone();
            let control = match &w.kind {
                Kind::TextBox(opts) if opts.rows.is_some() => {
                    let rows = opts.rows.unwrap_or(3);
                    let placeholder = opts.placeholder.clone().unwrap_or_default();
                    let value = opts.value.clone();
                    let state = cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .placeholder(placeholder)
                            .default_value(value)
                            .rows(rows)
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this,
                              state: &Entity<TextareaState>,
                              event: &InputEvent,
                              window,
                              cx| {
                            match event {
                                InputEvent::Change => {
                                    let text = state.read(cx).value().to_string();
                                    this.dispatch(
                                        Event::Change(
                                            wid.clone(),
                                            Value::string(text, Span::unknown()),
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                                InputEvent::Focus => this.session.focused = Some(wid.clone()),
                                _ => {}
                            }
                        },
                    ));
                    Control::Textarea(state)
                }
                Kind::TextBox(_) | Kind::Search(_) => {
                    let (placeholder, value, masked) = match &w.kind {
                        Kind::TextBox(o) => (
                            o.placeholder.clone().unwrap_or_default(),
                            o.value.clone(),
                            o.password,
                        ),
                        Kind::Search(o) => (
                            o.placeholder.clone().unwrap_or_else(|| "Search".into()),
                            String::new(),
                            false,
                        ),
                        _ => (String::new(), String::new(), false),
                    };
                    let state = cx.new(|cx| {
                        InputState::new(window, cx)
                            .placeholder(placeholder)
                            .default_value(value)
                            .masked(masked)
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this, state: &Entity<InputState>, event: &InputEvent, window, cx| {
                            match event {
                                InputEvent::Change => {
                                    let text = state.read(cx).value().to_string();
                                    this.dispatch(
                                        Event::Change(
                                            wid.clone(),
                                            Value::string(text, Span::unknown()),
                                        ),
                                        window,
                                        cx,
                                    );
                                }
                                InputEvent::PressEnter { .. } => {
                                    this.dispatch(Event::Submit(wid.clone()), window, cx)
                                }
                                InputEvent::Focus => this.session.focused = Some(wid.clone()),
                                _ => {}
                            }
                        },
                    ));
                    Control::Input(state)
                }
                Kind::Select(_) => {
                    let items = self.item_texts(&w);
                    let selected = self.session.selection(&id).highlight.map(IndexPath::new);
                    let state = cx.new(|cx| {
                        SelectState::new(SearchableVec::new(items), selected, window, cx)
                            .searchable(true)
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this,
                              _state,
                              event: &SelectEvent<SearchableVec<String>>,
                              window,
                              cx| {
                            let SelectEvent::Confirm(choice) = event;
                            let widget = this.session.widget(&wid).cloned();
                            let index = match (choice, widget) {
                                (Some(text), Some(w)) => {
                                    this.item_texts(&w).iter().position(|t| t == text)
                                }
                                _ => None,
                            };
                            this.dispatch(Event::Highlight(wid.clone(), index), window, cx);
                        },
                    ));
                    Control::Select(state)
                }
                Kind::Slider(opts) => {
                    let (min, max, step, ints) = (opts.min, opts.max, opts.step, opts.ints);
                    let value = self
                        .session
                        .value(&id)
                        .and_then(|v| v.as_float().ok())
                        .unwrap_or(opts.value);
                    let state = cx.new(|_| {
                        SliderState::new()
                            .min(min as f32)
                            .max(max as f32)
                            .step(step as f32)
                            .default_value(value as f32)
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this, _state, event: &SliderEvent, window, cx| match event {
                            SliderEvent::Change(v) => {
                                let effects = this
                                    .session
                                    .preview_value(&wid, slider_value(v.start() as f64, ints));
                                this.run_effects(effects, false, window, cx);
                                cx.notify();
                            }
                            SliderEvent::Release(v) => this.dispatch(
                                Event::Change(wid.clone(), slider_value(v.start() as f64, ints)),
                                window,
                                cx,
                            ),
                        },
                    ));
                    Control::Slider(state)
                }
                Kind::Table(opts) => {
                    let on_check = self.on_check(&id, cx);
                    let multi = opts.multi;
                    let colors = self.session.file_colors().cloned();
                    let types = self.session.type_colors().clone();
                    let state = cx.new(|cx| {
                        let rows = RowsDelegate::new(multi, Some(on_check), colors, types);
                        TableState::new(rows, window, cx)
                            .col_movable(false)
                            .col_selectable(false)
                            .row_header(false)
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this,
                              state: &Entity<TableState<RowsDelegate>>,
                              event: &TableEvent,
                              window,
                              cx| {
                            let source = |ix: usize, cx: &App| {
                                state.read(cx).delegate().source.get(ix).copied()
                            };
                            match event {
                                TableEvent::SelectRow(ix) => {
                                    let s = source(*ix, cx);
                                    this.dispatch(Event::Highlight(wid.clone(), s), window, cx);
                                }
                                TableEvent::DoubleClickedRow(ix) => {
                                    let s = source(*ix, cx);
                                    this.dispatch(Event::Highlight(wid.clone(), s), window, cx);
                                    this.dispatch(Event::Submit(wid.clone()), window, cx);
                                }
                                _ => {}
                            }
                        },
                    ));
                    Control::Table(state)
                }
                Kind::List(opts) => {
                    let on_check = self.on_check(&id, cx);
                    let multi = opts.multi;
                    let colors = self.session.file_colors().cloned();
                    let state = cx.new(|cx| {
                        ListState::new(
                            ItemsDelegate::new(multi, Some(on_check), colors),
                            window,
                            cx,
                        )
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this,
                              state: &Entity<ListState<ItemsDelegate>>,
                              event: &ListEvent,
                              window,
                              cx| {
                            let source = |ix: &IndexPath, cx: &App| {
                                state.read(cx).delegate().source.get(ix.row).copied()
                            };
                            match event {
                                ListEvent::Select(ix) => {
                                    let s = source(ix, cx);
                                    this.dispatch(Event::Highlight(wid.clone(), s), window, cx);
                                }
                                ListEvent::Confirm(ix) => {
                                    let s = source(ix, cx);
                                    this.dispatch(Event::Highlight(wid.clone(), s), window, cx);
                                    let enter = std::mem::take(&mut this.list_enter);
                                    if enter || this.list_clicks >= 2 {
                                        this.dispatch(Event::Submit(wid.clone()), window, cx);
                                    }
                                }
                                ListEvent::Cancel => {}
                            }
                        },
                    ));
                    Control::List(state)
                }
                Kind::Tree(opts) => {
                    let state = cx.new(|cx| TreeState::new(cx));
                    // Only a walk's nodes are files; a data tree's are keys.
                    let colors = match (&opts.walk, self.session.file_colors()) {
                        (Some(_), Some(files)) => {
                            TreeColors::Files(Rc::new(RefCell::new(NameStyles::new(files.clone()))))
                        }
                        (Some(_), None) => TreeColors::Plain,
                        (None, _) => TreeColors::Values(Rc::default()),
                    };
                    let wid = id.clone();
                    self._subscriptions.push(cx.observe_in(
                        &state,
                        window,
                        move |this, state: Entity<TreeState>, window, cx| {
                            let path = state.read(cx).selected_item().map(|i| i.id.to_string());
                            if path.is_some() && path != this.session.selection(&wid).path {
                                this.dispatch(Event::HighlightPath(wid.clone(), path), window, cx);
                            }
                        },
                    ));
                    Control::Tree(state, colors)
                }
                Kind::Log { .. } => Control::Log(ScrollHandle::new()),
                Kind::Markdown { .. } => {
                    Control::Markdown(cx.new(|cx| TextViewState::markdown("", cx)))
                }
                _ => continue,
            };
            self.controls.insert(
                id,
                Slot {
                    control,
                    revision: u64::MAX,
                    value_revision: 0,
                },
            );
        }
    }

    /// The callback a table or list check box calls.
    fn on_check(&self, id: &str, cx: &mut Context<Self>) -> OnCheck {
        let weak = cx.weak_entity();
        let id = id.to_string();
        std::rc::Rc::new(
            move |source: usize, on: bool, window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    // A quick tick and untick is a double-click to the list
                    // under the box; it must not submit.
                    this.list_clicks = 0;
                    this.dispatch(Event::Check(id.clone(), source, on), window, cx)
                });
            },
        )
    }

    /// The text each item of a select or radio shows.
    fn item_texts(&self, w: &Widget) -> Vec<String> {
        let display = match &w.kind {
            Kind::Select(o) | Kind::Radio(o) | Kind::List(o) => o.display.clone(),
            _ => None,
        };
        self.session
            .rows(&w.id)
            .iter()
            .map(|item| text::item_text(item, display.as_deref(), &self.session.config))
            .collect()
    }

    /// Push what hooks and sources changed into the GPUI controls.
    fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.controls.keys().cloned().collect();
        let font_size = self.settings.font_size;
        for id in ids {
            let revision = self.session.revision(&id);
            let value_revision = self.session.value_revision(&id);
            let Some(widget) = self.session.widget(&id).cloned() else {
                continue;
            };
            let Some(slot) = self.controls.get(&id) else {
                continue;
            };
            let rows_changed = slot.revision != revision;
            let value_changed = slot.value_revision != value_revision;
            if !rows_changed && !value_changed {
                continue;
            }
            let text_value = self
                .session
                .value(&id)
                .and_then(|v| v.coerce_string().ok())
                .unwrap_or_default();
            let selection = self.session.selection(&id);
            match &slot.control {
                Control::Input(state) if value_changed => {
                    state.update(cx, |s, cx| s.set_value(text_value.clone(), window, cx));
                }
                Control::Textarea(state) if value_changed => {
                    state.update(cx, |s, cx| s.set_value(text_value.clone(), window, cx));
                }
                Control::Select(state) => {
                    let items = self.item_texts(&widget);
                    let selected = selection.highlight.map(IndexPath::new);
                    state.update(cx, |s, cx| {
                        if rows_changed {
                            s.set_items(SearchableVec::new(items), window, cx);
                        }
                        s.set_selected_index(selected, window, cx);
                    });
                }
                Control::Slider(state) if value_changed => {
                    let v = self
                        .session
                        .value(&id)
                        .and_then(|v| v.as_float().ok())
                        .unwrap_or(0.0);
                    state.update(cx, |s, cx| s.set_value(v as f32, window, cx));
                }
                Control::Table(state) => {
                    // A checkbox toggle changes only the value; the rows
                    // are reloaded when they or the search change.
                    let rows = rows_changed.then(|| self.session.rows(&id));
                    let visible = rows.as_deref().map(|r| self.session.visible_of(&id, r));
                    let columns = match &widget.kind {
                        Kind::Table(o) => o.columns.as_deref(),
                        _ => None,
                    };
                    let path_columns = self.session.path_columns(&id);
                    let config = &self.session.config;
                    state.update(cx, |t, cx| {
                        let d = t.delegate_mut();
                        if let (Some(all), Some(visible)) = (&rows, &visible) {
                            d.load(
                                Rows::new(all, visible, path_columns),
                                columns,
                                config,
                                font_size,
                            );
                        }
                        d.checked = selection.checked.clone();
                        t.refresh(cx);
                        let position = selection
                            .highlight
                            .and_then(|h| t.delegate().position_of(h));
                        if let Some(p) = position
                            && t.selected_row() != Some(p)
                        {
                            t.set_selected_row(p, cx);
                            t.scroll_to_row(p, cx);
                        }
                    });
                }
                Control::List(state) => {
                    let rows = rows_changed.then(|| self.session.rows(&id));
                    let visible = rows.as_deref().map(|r| self.session.visible_of(&id, r));
                    let display = match &widget.kind {
                        Kind::List(o) => o.display.as_deref(),
                        _ => None,
                    };
                    let path_columns = self.session.path_columns(&id);
                    let config = &self.session.config;
                    state.update(cx, |l, cx| {
                        let d = l.delegate_mut();
                        if let (Some(all), Some(visible)) = (&rows, &visible) {
                            d.load(Rows::new(all, visible, path_columns), display, config);
                        }
                        d.checked = selection.checked.clone();
                        let position = selection
                            .highlight
                            .and_then(|h| l.delegate().position_of(h))
                            .map(IndexPath::new);
                        l.set_selected_index(position, window, cx);
                        cx.notify();
                    });
                }
                Control::Tree(state, colors) if rows_changed => {
                    let nodes = self.session.tree(&id);
                    if let TreeColors::Values(values) = colors {
                        let types = self.session.type_colors();
                        let mut values = values.borrow_mut();
                        values.clear();
                        let mut stack: Vec<&TreeNode> = nodes.iter().collect();
                        while let Some(node) = stack.pop() {
                            if let (Some(at), Some(style)) =
                                (node.value_at(), node.shown().and_then(|v| types.style(v)))
                            {
                                values.insert(node.path.clone().into(), (at, style));
                            }
                            stack.extend(&node.children);
                        }
                    }
                    let expand = nodes.len() == 1;
                    let items: Vec<TreeItem> = nodes.iter().map(|n| tree_item(n, expand)).collect();
                    let path = selection.path.clone();
                    state.update(cx, |t, cx| {
                        t.set_items(items, cx);
                        if let Some(path) = path
                            && let Some(ix) = t.index_of(&SharedString::from(path))
                        {
                            t.set_selected_index(Some(ix), cx);
                        }
                    });
                }
                Control::Log(handle) if rows_changed => {
                    // The new lines have no layout yet; scroll once they do.
                    let handle = handle.clone();
                    window.on_next_frame(move |_, _| handle.scroll_to_bottom());
                }
                Control::Markdown(state) => {
                    let text = self.session.text(&id);
                    state.update(cx, |s, cx| s.set_text(&text, cx));
                }
                _ => {}
            }
            if let Some(slot) = self.controls.get_mut(&id) {
                slot.revision = revision;
                slot.value_revision = value_revision;
            }
        }
    }

    // -----------------------------------------------------------------
    // Rendering
    // -----------------------------------------------------------------

    /// Render siblings top to bottom (`vertical`) or side by side. A run of
    /// neighbouring tabs becomes one tab bar.
    fn render_children(
        &mut self,
        children: &[Widget],
        vertical: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < children.len() {
            let w = &children[i];
            if matches!(w.kind, Kind::Tab { .. }) {
                let start = i;
                while i < children.len() && matches!(children[i].kind, Kind::Tab { .. }) {
                    i += 1;
                }
                let tabs = children[start..i].to_vec();
                let el = self.render_tabs(&tabs, window, cx);
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .child(el)
                        .into_any_element(),
                );
                continue;
            }
            i += 1;
            if !self.is_inline(w) {
                continue;
            }
            let el = self.render_widget(w, window, cx);
            out.push(self.sized(el, w, vertical, window));
        }
        out
    }

    /// Menus and titlebar/status labels are window chrome, not layout.
    fn is_inline(&self, w: &Widget) -> bool {
        match &w.kind {
            Kind::Menu { .. } => false,
            Kind::Label(o) => o.placement == LabelPlacement::Inline,
            _ => true,
        }
    }

    /// Wrap a widget so it takes its share of the parent: data widgets and
    /// containers stretch, controls keep their natural size, and
    /// `--width`/`--height` override both.
    fn sized(&self, el: AnyElement, w: &Widget, vertical: bool, window: &Window) -> AnyElement {
        let (main, cross) = if vertical {
            (w.layout.height, w.layout.width)
        } else {
            (w.layout.width, w.layout.height)
        };
        let mut wrapper = div().flex().flex_col().min_w_0().min_h_0();
        wrapper = match main {
            // A share grows into the free space; `flex_none` would undo that.
            Some(size @ Size::Fr(_)) => apply_size(wrapper, size, vertical, window),
            Some(size) => apply_size(wrapper, size, vertical, window).flex_none(),
            None if w.fills() => wrapper.flex_1(),
            None => wrapper.flex_none(),
        };
        wrapper = match cross {
            Some(size) => apply_size(wrapper, size, !vertical, window),
            None if vertical && style::natural_width(&w.kind) => wrapper.items_start(),
            None if vertical => wrapper.w_full(),
            None => wrapper.justify_center(),
        };
        wrapper.child(el).into_any_element()
    }

    fn render_widget(
        &mut self,
        w: &Widget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = w.id.clone();
        let theme = cx.theme().clone();
        match &w.kind {
            Kind::Row { gap } => h_flex()
                .w_full()
                // gpui-component's h_flex centers its children; a row that
                // fills stretches them so tables and charts get a height.
                .when(w.fills(), |d| d.h_full().items_stretch())
                .when(!w.fills(), |d| d.items_center())
                .gap(px(gap.unwrap_or(8.)))
                .children(self.render_children(&w.children, false, window, cx))
                .into_any_element(),
            Kind::Column { gap, scroll } => {
                let col = v_flex()
                    .w_full()
                    .when(w.fills() || *scroll, |d| d.h_full())
                    .gap(px(gap.unwrap_or(8.)))
                    .children(self.render_children(&w.children, true, window, cx));
                if *scroll {
                    col.overflow_y_scrollbar()
                        .id(SharedString::from(id))
                        .into_any_element()
                } else {
                    col.into_any_element()
                }
            }
            Kind::Split { vertical, sizes } => self.render_split(w, *vertical, sizes, window, cx),
            Kind::Tab { .. } => self.render_tabs(std::slice::from_ref(w), window, cx),
            Kind::Box { title } => GroupBox::new()
                .title(SharedString::from(title.clone()))
                .outline()
                .size_full()
                .child(v_flex().size_full().gap_2().children(self.render_children(
                    &w.children,
                    true,
                    window,
                    cx,
                )))
                .into_any_element(),
            Kind::Form => {
                let mut form = v_form();
                for child in w.children.clone() {
                    let label = form_label(&child);
                    let el = self.render_widget(&child, window, cx);
                    let f = match label {
                        Some(l) => field().label(l).child(el),
                        None => field().child(el),
                    };
                    form = form.child(f);
                }
                form.into_any_element()
            }
            Kind::Label(opts) => {
                let text = self.session.text(&id);
                let scale = self.settings.font_size / 14.0;
                let mut el = div()
                    .text_size(px(opts.size.px() * scale))
                    .child(style::ansi_text(text, &theme));
                if opts.bold
                    || matches!(
                        opts.size,
                        crate::model::widget::TextSize::H1
                            | crate::model::widget::TextSize::H2
                            | crate::model::widget::TextSize::H3
                    )
                {
                    el = el.font_weight(if opts.bold {
                        FontWeight::BOLD
                    } else {
                        FontWeight::SEMIBOLD
                    });
                }
                if opts.muted {
                    el = el.text_color(theme.muted_foreground);
                }
                if let Some(c) = opts.color.as_deref().and_then(|c| style::color(c, &theme)) {
                    el = el.text_color(c);
                }
                el.into_any_element()
            }
            Kind::Markdown { .. } => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Markdown(state)) => div()
                    .size_full()
                    .child(
                        TextView::new(state)
                            .selectable(true)
                            .scrollable(true)
                            .size_full(),
                    )
                    .into_any_element(),
                _ => div().into_any_element(),
            },
            Kind::Image { .. } => {
                let path = self
                    .session
                    .value(&id)
                    .and_then(|v| v.coerce_string().ok())
                    .unwrap_or_default();
                if path.is_empty() {
                    return muted_text("no image", &theme);
                }
                let full: PathBuf = text::resolve_path(&self.session.cwd, &path);
                let name = path.clone();
                let muted = theme.muted_foreground;
                img(full)
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .with_fallback(move || {
                        div()
                            .text_color(muted)
                            .child(format!("cannot load {name}"))
                            .into_any_element()
                    })
                    .into_any_element()
            }
            Kind::Progress { label, .. } => {
                let fraction = self.session.progress(&id);
                h_flex()
                    .w_full()
                    .gap_3()
                    .when_some(label.clone(), |d, l| d.child(l))
                    .child(div().flex_1().child(
                        Progress::new(SharedString::from(id)).value((fraction * 100.0) as f32),
                    ))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(format!("{:.0}%", fraction * 100.0)),
                    )
                    .into_any_element()
            }
            Kind::Separator { vertical, label } => {
                let sep = if *vertical {
                    Separator::vertical()
                } else {
                    Separator::horizontal()
                };
                match label {
                    Some(l) => sep.label(l.clone()).into_any_element(),
                    None => sep.into_any_element(),
                }
            }
            Kind::Preview { line_numbers, .. } => {
                let pending = self.session.resolved(&id).is_some_and(|r| r.pending);
                let painted = self.paint_preview(&id, *line_numbers, cx);
                self.text_pane(&id, &painted, pending, &theme)
            }
            Kind::Log { .. } => {
                let rows = self.session.rows(&id);
                let visible = self.session.visible(&id);
                let config = self.session.config.clone();
                let lines: Vec<String> = visible
                    .iter()
                    .filter_map(|i| rows.get(*i))
                    .map(|v| text::cell_text(v, &config))
                    .collect();
                let handle = match self.controls.get(&id).map(|s| &s.control) {
                    Some(Control::Log(h)) => h.clone(),
                    _ => ScrollHandle::new(),
                };
                div()
                    .id(SharedString::from(id))
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius)
                    .p_2()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(theme.mono_font_size)
                    .children(
                        lines
                            .into_iter()
                            .map(|l| div().child(style::ansi_text(l, &theme))),
                    )
                    .into_any_element()
            }
            Kind::Chart(opts) => self.render_chart(&id, opts, &theme),
            Kind::Button { label, variant } => {
                let label = match self.session.value(&id) {
                    Some(Value::String { val, .. }) => val.clone(),
                    _ => label.clone(),
                };
                let wid = id.clone();
                let mut button = Button::new(SharedString::from(id))
                    .label(label)
                    .disabled(w.disabled)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dispatch(Event::Click(wid.clone()), window, cx)
                    }));
                button = match variant {
                    Variant::Default => button,
                    Variant::Primary => button.primary(),
                    Variant::Danger => button.danger(),
                    Variant::Ghost => button.ghost(),
                    Variant::Outline => button.outline(),
                };
                button.into_any_element()
            }
            Kind::TextBox(opts) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Input(state)) => {
                    let input = Input::new(state).disabled(w.disabled);
                    if opts.password {
                        input.mask_toggle().into_any_element()
                    } else {
                        input.into_any_element()
                    }
                }
                Some(Control::Textarea(state)) => {
                    Textarea::new(state).disabled(w.disabled).into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::Search(_) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Input(state)) => Input::new(state).cleanable(true).into_any_element(),
                _ => div().into_any_element(),
            },
            Kind::Checkbox { label, .. } | Kind::Switch { label, .. } => {
                let checked = self
                    .session
                    .value(&id)
                    .and_then(|v| v.as_bool().ok())
                    .unwrap_or(false);
                let wid = id.clone();
                let on_click = cx.listener(move |this, on: &bool, window, cx| {
                    this.dispatch(
                        Event::Change(wid.clone(), Value::bool(*on, Span::unknown())),
                        window,
                        cx,
                    )
                });
                if matches!(w.kind, Kind::Checkbox { .. }) {
                    Checkbox::new(SharedString::from(id))
                        .label(label.clone())
                        .checked(checked)
                        .disabled(w.disabled)
                        .on_click(on_click)
                        .into_any_element()
                } else {
                    Switch::new(SharedString::from(id))
                        .label(label.clone())
                        .checked(checked)
                        .disabled(w.disabled)
                        .on_click(on_click)
                        .into_any_element()
                }
            }
            Kind::Radio(opts) => {
                let items = self.item_texts(w);
                let selected = self.session.selection(&id).highlight;
                let wid = id.clone();
                let group = if opts.horizontal {
                    RadioGroup::horizontal(SharedString::from(id))
                } else {
                    RadioGroup::vertical(SharedString::from(id))
                };
                group
                    .children(items)
                    .selected_index(selected)
                    .disabled(w.disabled)
                    .on_click(cx.listener(move |this, ix: &usize, window, cx| {
                        this.dispatch(Event::Highlight(wid.clone(), Some(*ix)), window, cx)
                    }))
                    .into_any_element()
            }
            Kind::Select(opts) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Select(state)) => Select::new(state)
                    .placeholder(opts.placeholder.clone().unwrap_or_else(|| "Select…".into()))
                    .disabled(w.disabled)
                    .into_any_element(),
                _ => div().into_any_element(),
            },
            Kind::Slider(_) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Slider(state)) => {
                    let shown = self
                        .session
                        .value(&id)
                        .map(|v| text::cell_text(v, &self.session.config))
                        .unwrap_or_default();
                    h_flex()
                        .w_full()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .child(Slider::new(state).disabled(w.disabled)),
                        )
                        .child(div().min_w(px(40.)).text_right().child(shown))
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::Table(opts) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Table(state)) => {
                    let pending = self.session.resolved(&id).is_some_and(|r| r.pending);
                    let error = self.session.resolved(&id).and_then(|r| r.error.clone());
                    // gpui-component's table has no Enter binding, so the
                    // wrapper submits the highlighted row, as a double-click does.
                    let wid = id.clone();
                    v_flex()
                        .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                            if ev.keystroke.key == "enter" && !ev.keystroke.modifiers.modified() {
                                cx.stop_propagation();
                                this.dispatch(Event::Submit(wid.clone()), window, cx);
                            }
                        }))
                        .size_full()
                        .gap_1()
                        .when_some(opts.title.clone(), |d, t| {
                            d.child(div().font_semibold().child(t))
                        })
                        .when_some(error, |d, e| {
                            d.child(div().text_color(theme.danger).child(e))
                        })
                        .when(pending, |d| d.child(muted_text("loading…", &theme)))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .child(DataTable::new(state).stripe(true).bordered(true)),
                        )
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::List(_) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::List(state)) => div()
                    // Each input resets the other's mark: the list can swallow
                    // an Enter without confirming (nothing selected), and that
                    // must not turn the next single click into a submit.
                    .capture_action(cx.listener(|this, _: &Confirm, _, _| {
                        this.list_enter = true;
                        this.list_clicks = 0;
                    }))
                    .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, _, _| {
                        this.list_enter = false;
                        this.list_clicks = ev.click_count;
                    }))
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius)
                    .child(List::new(state))
                    .into_any_element(),
                _ => div().into_any_element(),
            },
            Kind::Tree(opts) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Tree(state, colors)) => {
                    let colors = colors.clone();
                    let backdrop = style::Backdrop::new(style::Surface::ListRow, &theme);
                    v_flex()
                        .size_full()
                        .gap_1()
                        .when_some(opts.title.clone(), |d, t| {
                            d.child(div().font_semibold().child(t))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .border_1()
                                .border_color(theme.border)
                                .rounded(theme.radius)
                                .child(tree(state, move |ix, entry, selected, _window, cx| {
                                    let marker = if entry.is_folder() {
                                        if entry.is_expanded() { "▾ " } else { "▸ " }
                                    } else {
                                        "  "
                                    };
                                    let item = entry.item();
                                    let (from, label_style) = colors
                                        .of(&item.id)
                                        .map_or((0, None), |(at, s)| (at, Some(s)));
                                    ListItem::new(ix)
                                        .selected(selected)
                                        .pl(px(8. + 14. * entry.depth() as f32))
                                        .child(h_flex().child(marker).child(style::styled_from(
                                            item.label.to_string(),
                                            from,
                                            label_style,
                                            cx.theme(),
                                            &backdrop,
                                        )))
                                })),
                        )
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::Menu { .. } => div().into_any_element(),
        }
    }

    fn render_split(
        &mut self,
        w: &Widget,
        vertical: bool,
        sizes: &[Size],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let children: Vec<Widget> = w
            .children
            .iter()
            .filter(|c| self.is_inline(c))
            .cloned()
            .collect();
        let viewport = window.viewport_size();
        let total = if vertical {
            f32::from(viewport.height) - 80.0
        } else {
            f32::from(viewport.width) - 32.0
        };
        let px_sizes = Size::resolve(sizes, children.len(), total.max(200.0));
        let id = SharedString::from(w.id.clone());
        let mut group = if vertical {
            v_resizable(id)
        } else {
            h_resizable(id)
        };
        let last = children.len().saturating_sub(1);
        for (i, child) in children.iter().enumerate() {
            let el = self.render_widget(child, window, cx);
            let mut panel = resizable_panel()
                .size_range(px(60.)..px(f32::MAX))
                .child(div().size_full().p_1().child(el));
            if !sizes.is_empty() && i < last {
                panel = panel.size(px(px_sizes[i]));
            }
            group = group.child(panel);
        }
        group.into_any_element()
    }

    fn render_tabs(
        &mut self,
        tabs: &[Widget],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(first) = tabs.first() else {
            return div().into_any_element();
        };
        let bar = self.session.tab_group_of(&first.id);
        let page = self.session.page(&bar).min(tabs.len().saturating_sub(1));
        let titles: Vec<String> = tabs
            .iter()
            .map(|t| match &t.kind {
                Kind::Tab { title } => title.clone(),
                _ => t.id.clone(),
            })
            .collect();
        let children = tabs
            .get(page)
            .map(|t| t.children.clone())
            .unwrap_or_default();
        let bar_id = bar.clone();
        v_flex()
            .size_full()
            .child(
                TabBar::new(SharedString::from(bar))
                    .underline()
                    .selected_index(page)
                    .children(titles.into_iter().map(|t| Tab::new().label(t)))
                    .on_click(cx.listener(move |this, ix: &usize, window, cx| {
                        this.dispatch(Event::Page(bar_id.clone(), *ix), window, cx)
                    })),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .pt_2()
                    .gap_2()
                    .children(self.render_children(&children, true, window, cx)),
            )
            .into_any_element()
    }

    /// A preview's scrolling pane. When the text has a gutter, line numbers
    /// run down it on the left and lines don't wrap, so each number stays
    /// level with its line.
    fn text_pane(
        &self,
        id: &str,
        painted: &PaintedText,
        pending: bool,
        theme: &gpui::component::Theme,
    ) -> AnyElement {
        let waiting = pending && painted.text.is_empty();
        let body = if waiting {
            StyledText::new("loading…")
        } else {
            painted.styled()
        };
        let pane = div()
            .id(SharedString::from(id.to_string()))
            .size_full()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .p_2()
            .overflow_scroll()
            .font_family(theme.mono_font_family.clone())
            .text_size(theme.mono_font_size)
            .when(pending, |d| d.text_color(theme.muted_foreground));
        let Some(gutter) = painted.gutter.clone().filter(|_| !waiting) else {
            return pane.child(body).into_any_element();
        };
        pane.child(
            h_flex()
                .items_start()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .child(gutter),
                )
                .child(div().flex_none().whitespace_nowrap().child(body)),
        )
        .into_any_element()
    }

    /// What preview `id` shows, colored. ANSI escapes in the text give its
    /// colors. Without them, the text of a file is highlighted by its
    /// syntax off the UI thread, so a big file never holds up a frame;
    /// Nushell files go to the shell's `nu-highlight`, which bat's grammars
    /// lack and which knows the user's `color_config`. The text shows plain
    /// until its colors arrive.
    ///
    /// `numbered`: the preview has `--line-numbers`, so the text gets a
    /// gutter.
    fn paint_preview(&mut self, id: &str, numbered: bool, cx: &mut Context<Self>) -> PaintedText {
        let key = PaintKey {
            revision: self.session.revision(id),
            value_revision: self.session.value_revision(id),
            dark: cx.theme().is_dark(),
        };
        if let Some(painted) = self.painted.get(id)
            && painted.key == key
        {
            return painted.clone();
        }
        let text = self.session.text(id);
        // Replacing or removing the coloring under way for the old text
        // drops it, and the shell then skips its `nu-highlight` request.
        let painted = match ansi::parse(&text) {
            Some(colored) => {
                self.painting.remove(id);
                PaintedText::colored(key, colored, numbered, cx.theme())
            }
            None => {
                let plain = PaintedText::plain(key, text, numbered);
                match self.session.preview_file(id) {
                    Some(path) => self.highlight_file(id, key, plain.text.clone(), &path, cx),
                    None => {
                        self.painting.remove(id);
                    }
                }
                plain
            }
        };
        self.painted.insert(id.to_string(), painted.clone());
        painted
    }

    /// Color `text`, the start of the file at `path`, in the background,
    /// and show it in preview `id` if it still shows the same text.
    fn highlight_file(
        &mut self,
        id: &str,
        key: PaintKey,
        text: SharedString,
        path: &Path,
        cx: &mut Context<Self>,
    ) {
        let nushell = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("nu") || ext.eq_ignore_ascii_case("nuon"));
        // The runs, and the text they cover when it isn't `text` itself:
        // `nu-highlight` sends back its own copy.
        let colored: Task<Option<(Option<String>, Spans)>> = if nushell {
            let (reply, result) = oneshot::channel();
            if self
                .calls
                .send(CallRequest::Highlight {
                    source: text.to_string(),
                    reply,
                })
                .is_err()
            {
                return;
            }
            cx.background_spawn(async move {
                let (text, spans) = ansi::parse(&result.await.ok()?.ok()?)?.into_parts();
                Some((Some(text), spans))
            })
        } else {
            let path = path.to_path_buf();
            cx.background_spawn(
                async move { Some((None, syntax::highlight(&text, &path, key.dark)?)) },
            )
        };
        let wid = id.to_string();
        let task = cx.spawn(async move |this, cx| {
            let Some((text, spans)) = colored.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(painted) = this.painted.get_mut(&wid)
                    && painted.key == key
                {
                    painted.paint(text, &spans, cx.theme());
                    cx.notify();
                }
            });
        });
        self.painting.insert(id.to_string(), task);
    }

    /// A popup over the window while a hook runs long: it says the window
    /// is working and keeps clicks from piling up more hooks behind it.
    fn busy_popup(theme: &gpui::component::Theme) -> AnyElement {
        div()
            .id("gui-busy")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.background.opacity(0.4))
            .occlude()
            .child(
                h_flex()
                    .gap_3()
                    .px_5()
                    .py_3()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .text_color(theme.popover_foreground)
                    .shadow_lg()
                    .child(Spinner::new().color(theme.primary))
                    .child("Working…"),
            )
            .into_any_element()
    }

    fn render_chart(
        &self,
        id: &str,
        opts: &crate::model::widget::ChartOptions,
        theme: &gpui::component::Theme,
    ) -> AnyElement {
        let rows = self.session.rows(id);
        let columns = text::columns_of(&rows);
        let x_col = opts.x.clone().or_else(|| columns.first().cloned());
        let y_col = opts.y.clone().or_else(|| {
            columns
                .iter()
                .find(|c| {
                    rows.first()
                        .and_then(|r| text::cell(r, c))
                        .is_some_and(|v| chart_number(v).is_some())
                })
                .cloned()
        });
        let (Some(x_col), Some(y_col)) = (x_col, y_col) else {
            return muted_text("nothing to chart: no number column", theme);
        };
        let config = self.session.config.clone();
        let points: Vec<Point> = rows
            .iter()
            .filter_map(|r| {
                let y = chart_number(text::cell(r, &y_col)?)?;
                let x = text::cell(r, &x_col)
                    .map(|v| text::cell_text(v, &config))
                    .unwrap_or_default();
                Some(Point {
                    label: x.into(),
                    value: y,
                })
            })
            .collect();
        if points.is_empty() {
            return muted_text("nothing to chart", theme);
        }
        let chart_id = SharedString::from(format!("{id}-chart"));
        let chart: AnyElement = match opts.kind {
            ChartKind::Bar => BarChart::new(points)
                .id(chart_id)
                .appear(false)
                .band(|p: &Point| p.label.clone())
                .value(|p: &Point| p.value)
                .into_any_element(),
            ChartKind::Line => LineChart::new(points)
                .id(chart_id)
                .appear(false)
                .x(|p: &Point| p.label.clone())
                .y(|p: &Point| p.value)
                .dot()
                .into_any_element(),
            ChartKind::Area => AreaChart::new(points)
                .id(chart_id)
                .appear(false)
                .x(|p: &Point| p.label.clone())
                .y(|p: &Point| p.value)
                .stroke(theme.chart_1)
                .fill(theme.chart_1.opacity(0.3))
                .into_any_element(),
            ChartKind::Pie => {
                let palette = [
                    theme.chart_1,
                    theme.chart_2,
                    theme.chart_3,
                    theme.chart_4,
                    theme.chart_5,
                ];
                let labels: Vec<(SharedString, gpui::Hsla)> = points
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.label.clone(), palette[i % palette.len()]))
                    .collect();
                let colored: Vec<(Point, gpui::Hsla)> = points
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| (p, palette[i % palette.len()]))
                    .collect();
                h_flex()
                    .size_full()
                    .gap_4()
                    .child(
                        div().flex_1().h_full().child(
                            PieChart::new(colored)
                                .id(chart_id)
                                .appear(false)
                                .value(|p: &(Point, gpui::Hsla)| p.0.value as f32)
                                .color(|p: &(Point, gpui::Hsla)| p.1)
                                .inner_radius_ratio(0.5),
                        ),
                    )
                    .child(v_flex().gap_1().children(labels.into_iter().map(|(l, c)| {
                        h_flex()
                            .gap_2()
                            .child(div().size(px(10.)).rounded(px(2.)).bg(c))
                            .child(l)
                    })))
                    .into_any_element()
            }
        };
        v_flex()
            .size_full()
            .min_h(px(180.))
            .gap_1()
            .when_some(opts.title.clone(), |d, t| {
                d.child(div().font_semibold().child(t))
            })
            .child(div().flex_1().min_h_0().child(chart))
            .into_any_element()
    }

    fn render_menu_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menus: Vec<Widget> = self
            .session
            .app
            .iter()
            .into_iter()
            .filter(|w| matches!(w.kind, Kind::Menu { .. }))
            .cloned()
            .collect();
        if menus.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let view = cx.weak_entity();
        let mut bar = h_flex()
            .w_full()
            .px_2()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(theme.border);
        for menu in menus {
            let Kind::Menu { items } = &menu.kind else {
                continue;
            };
            for (i, item) in items.iter().enumerate() {
                let button_id = SharedString::from(format!("{}-{i}", menu.id));
                let label = item.name.clone();
                if item.items.is_empty() {
                    let view = view.clone();
                    let menu_id = menu.id.clone();
                    bar = bar.child(
                        Button::new(button_id)
                            .ghost()
                            .small()
                            .label(label)
                            .on_click(move |_, window, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.dispatch(Event::Menu(menu_id.clone(), vec![i]), window, cx)
                                });
                            }),
                    );
                } else {
                    let view = view.clone();
                    let menu_id = menu.id.clone();
                    let entries = item.items.clone();
                    bar = bar.child(
                        Button::new(button_id)
                            .ghost()
                            .small()
                            .label(label)
                            .dropdown_menu(move |popup, window, cx| {
                                build_menu(popup, &entries, &menu_id, vec![i], &view, window, cx)
                            }),
                    );
                }
            }
        }
        Some(bar.into_any_element())
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let texts: Vec<String> = self
            .session
            .app
            .iter()
            .into_iter()
            .filter(|w| matches!(&w.kind, Kind::Label(o) if o.placement == LabelPlacement::Status))
            .map(|w| self.session.text(&w.id))
            .collect();
        if texts.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        Some(
            h_flex()
                .w_full()
                .px_3()
                .py_1()
                .gap_4()
                .border_t_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .text_size(px(self.settings.font_size * 0.85))
                .text_color(theme.muted_foreground)
                .children(
                    texts
                        .into_iter()
                        .map(|t| div().child(style::ansi_text(t, &theme))),
                )
                .into_any_element(),
        )
    }
}

impl Drop for GuiWindow {
    fn drop(&mut self) {
        // However the window went away, `gui run` must get an answer.
        self.send_done();
    }
}

impl Render for GuiWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_controls(window, cx);
        let theme = cx.theme().clone();
        let roots: Vec<Widget> = self.session.app.widgets.clone();
        let body = self.render_children(&roots, true, window, cx);
        let menu_bar = self.render_menu_bar(cx);
        let status_bar = self.render_status_bar(cx);
        v_flex()
            .id("gui-root")
            .relative()
            .size_full()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(self.settings.font_size))
            .children(menu_bar)
            .child(v_flex().flex_1().min_h_0().p_3().gap_2().children(body))
            .children(status_bar)
            .when(self.busy, |d| d.child(Self::busy_popup(&theme)))
    }
}

/// A chart point: a label and a number.
#[derive(Clone)]
struct Point {
    label: SharedString,
    value: f64,
}

/// The number a chart plots for a cell: ints, floats, filesizes (bytes),
/// durations (nanoseconds).
fn chart_number(v: &Value) -> Option<f64> {
    match v {
        Value::Int { val, .. } => Some(*val as f64),
        Value::Float { val, .. } => Some(*val),
        Value::Filesize { val, .. } => Some(val.get() as f64),
        Value::Duration { val, .. } => Some(*val as f64),
        _ => None,
    }
}

fn tree_item(node: &TreeNode, expanded: bool) -> TreeItem {
    TreeItem::new(node.path.clone(), node.label.clone())
        .children(node.children.iter().map(|c| tree_item(c, false)))
        .expanded(expanded)
}

fn form_label(w: &Widget) -> Option<String> {
    match &w.kind {
        Kind::TextBox(o) => o.label.clone(),
        Kind::Select(o) | Kind::Radio(o) | Kind::List(o) => o.label.clone(),
        Kind::Slider(o) => o.label.clone(),
        _ => None,
    }
}

fn muted_text(text: &str, theme: &gpui::component::Theme) -> AnyElement {
    div()
        .text_color(theme.muted_foreground)
        .child(text.to_string())
        .into_any_element()
}

/// Set a width (`horizontal`) or height from a [`Size`].
fn apply_size(d: gpui::Div, size: Size, horizontal_main: bool, _window: &Window) -> gpui::Div {
    let horizontal = !horizontal_main;
    match (size, horizontal) {
        (Size::Px(n), true) => d.w(px(n)),
        (Size::Px(n), false) => d.h(px(n)),
        (Size::Percent(p), true) => d.w(relative(p / 100.)),
        (Size::Percent(p), false) => d.h(relative(p / 100.)),
        (Size::Fr(n), _) => d.flex_basis(relative(0.)).flex_grow(n),
    }
}

/// A dropdown menu's items, with submenus. Picking an item sends its index
/// path to the session.
fn build_menu(
    mut menu: PopupMenu,
    items: &[MenuItem],
    menu_id: &str,
    path: Vec<usize>,
    view: &gpui::WeakEntity<GuiWindow>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for (i, item) in items.iter().enumerate() {
        if item.name == "-" {
            menu = menu.separator();
            continue;
        }
        let mut item_path = path.clone();
        item_path.push(i);
        let label = match &item.key {
            Some(k) => format!("{}    {k}", item.name),
            None => item.name.clone(),
        };
        if item.items.is_empty() {
            let view = view.clone();
            let menu_id = menu_id.to_string();
            menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.dispatch(Event::Menu(menu_id.clone(), item_path.clone()), window, cx)
                });
            }));
        } else {
            let view = view.clone();
            let menu_id = menu_id.to_string();
            let sub = item.items.clone();
            menu = menu.submenu(label, window, cx, move |m, window, cx| {
                build_menu(m, &sub, &menu_id, item_path.clone(), &view, window, cx)
            });
        }
    }
    menu
}

#[cfg(test)]
mod tests {
    use gpui::component::Theme;

    use super::{HookCount, PaintKey, PaintedText, line_numbers};
    use crate::model::paint::{Color, Style};

    #[test]
    fn a_hook_a_finishing_one_starts_keeps_the_window_busy() {
        let mut hooks = HookCount::default();
        assert!(hooks.start(), "the first starts the wait for the popup");
        assert!(!hooks.start(), "its follow-up starts before it finishes");
        assert!(!hooks.finish());
        assert!(hooks.any(), "still busy between the two");
        assert!(hooks.finish());
        assert!(!hooks.any());
        assert!(hooks.finish(), "an extra finish stays at none");
    }

    #[test]
    fn a_gutter_is_built_for_line_numbers_only_and_kept_for_colors() {
        let key = PaintKey {
            revision: 1,
            value_revision: 0,
            dark: false,
        };
        assert!(
            PaintedText::plain(key, "a\nb".into(), false)
                .gutter
                .is_none()
        );

        let theme = Theme::default();
        let red = Style {
            foreground: Some(Color::Red),
            ..Style::default()
        };
        let mut painted = PaintedText::plain(key, "a\nb".into(), true);
        painted.paint(None, &vec![(0..1, red)], &theme);
        assert_eq!(painted.highlights.len(), 1);
        assert_eq!(painted.gutter.as_deref(), Some("1\n2"));

        painted.paint(Some("a\nb\nc".into()), &Vec::new(), &theme);
        assert_eq!(painted.text.as_ref(), "a\nb\nc");
        assert_eq!(painted.gutter.as_deref(), Some("1\n2\n3"));
        assert!(painted.highlights.is_empty());
    }

    #[test]
    fn the_gutter_numbers_every_line() {
        assert_eq!(line_numbers("a\nb\nc\n").as_ref(), "1\n2\n3");
        assert_eq!(line_numbers("").as_ref(), "1");
        let tall = "x\n".repeat(120);
        assert!(line_numbers(&tall).ends_with("\n120"));
    }
}
