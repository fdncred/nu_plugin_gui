//! The inspector. F12 docks a panel at the right of the window that tells
//! everything known about the widget under the pointer: the window, the
//! pointer, the widget's options, data, value and hooks, the control that
//! draws it, and what happened to it. The widget gets an outline and the
//! pointer turns into a crosshair over the GUI. An Alt-click pins a widget,
//! so the pointer can cross others on its way to the panel; F12 again
//! closes it.
//!
//! Widgets are found by where they were drawn. While the inspector is open,
//! the wrapper around each widget reports where its one child landed
//! (`on_children_prepainted`). The wrappers are drawn whether or not the
//! inspector is open, so opening it moves nothing.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::component::button::{Button, ButtonVariants as _};
use gpui::component::description_list::DescriptionList;
use gpui::component::tab::{Tab, TabBar};
use gpui::component::{
    ActiveTheme as _, IconName, Sizable as _, Theme, h_flex, resizable_panel, v_flex, v_resizable,
};
use gpui::{
    AnyElement, App, BorderStyle, Bounds, Context, CursorStyle, DispatchPhase, Div, Focusable,
    HitboxBehavior, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px, quad,
};

use super::{Control, GuiWindow, SETTINGS_KEYS, duration_text};
use crate::model::inspect::{self, Fact, LogEntry};
use crate::model::widget::{ChartKind, Kind};

/// The key that opens and closes the inspector. A plain function key
/// reaches the window from a terminal too, where Cmd chords don't.
pub(super) const TOGGLE_KEY: &str = "f12";

/// Most width the panel takes, in pixels.
const PANEL_WIDTH: f32 = 380.;

/// Most of a narrow window's width the panel takes.
const PANEL_SHARE: f32 = 0.45;

/// The width of a panel docked on the right of `window`, the inspector's or
/// a hook's.
pub(super) fn docked_width(window: &Window) -> Pixels {
    px(PANEL_WIDTH.min(f32::from(window.viewport_size().width) * PANEL_SHARE))
}

/// Width of the names in the panel: room for `--case-sensitive`.
const LABEL_WIDTH: f32 = 128.;

/// The facts' share of the panel's height when it opens; the event log
/// below them takes the rest until the divider is dragged.
const FACTS_SHARE: f32 = 0.6;

/// The panel's title and close button take about this much height.
const HEADER_HEIGHT: f32 = 60.;

/// A character's width in a monospace font, as a share of its size, for
/// lining up the log's numbers.
const MONO_ADVANCE: f32 = 0.6;

/// Which entries the event log shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogScope {
    /// Those of the widget the panel describes.
    Widget,
    /// Every entry, each with its widget's id.
    All,
}

/// Where each widget was drawn in a frame, in window coordinates and cut
/// to what shows, in the order the wrappers reported them.
type Drawn = Vec<(String, Bounds<Pixels>)>;

/// The inspector's state while it is open.
pub(super) struct Inspector {
    /// Filled as the frame being drawn lays out its widgets.
    frame: Rc<RefCell<Drawn>>,
    /// The last whole frame, which the panel describes.
    last: Drawn,
    pointer: Point<Pixels>,
    /// The widget last under the pointer. It stays when the pointer leaves
    /// every widget, such as for the panel.
    hovered: Option<String>,
    /// The widget an Alt-click pinned; it shows whatever is hovered.
    pinned: Option<String>,
    last_key: Option<String>,
    last_click: Option<String>,
    /// The session's facts about a widget: its id, the window's change
    /// count they were worked out at, and the facts. A table's take a copy
    /// of its rows, so they aren't worked out again per mouse move.
    facts: Option<(String, u64, Vec<Fact>)>,
    scroll: ScrollHandle,
    log_scope: LogScope,
    log_scroll: ScrollHandle,
    /// The scope and widget the log showed last, so the log can start at
    /// its newest entries when either changes.
    log_shown: Option<(LogScope, Option<String>)>,
}

impl Inspector {
    fn new(pointer: Point<Pixels>) -> Self {
        Self {
            frame: Rc::default(),
            last: Vec::new(),
            pointer,
            hovered: None,
            pinned: None,
            last_key: None,
            last_click: None,
            facts: None,
            scroll: ScrollHandle::new(),
            log_scope: LogScope::Widget,
            log_scroll: ScrollHandle::new(),
            log_shown: None,
        }
    }

    /// The widget the panel describes.
    fn target(&self) -> Option<&str> {
        self.pinned.as_deref().or(self.hovered.as_deref())
    }

    /// What the log shows: every entry until there is a widget to narrow
    /// it to.
    fn shown_scope(&self) -> LogScope {
        match self.target() {
            Some(_) => self.log_scope,
            None => LogScope::All,
        }
    }
}

/// The widget at `point`: the deepest one drawn there, and of equally deep
/// ones (a container that holds a single child sits at its depth plus one,
/// so this only happens between siblings) the smallest.
///
/// # Arguments
///
/// * `drawn` - where each widget was drawn
/// * `point` - a window position
/// * `depth` - how many containers a widget is inside
///
/// # Returns
///
/// The widget's id, or `None` when no widget was drawn at `point`.
fn hit_test(drawn: &Drawn, point: Point<Pixels>, depth: impl Fn(&str) -> usize) -> Option<&str> {
    let area = |b: &Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
    drawn
        .iter()
        .filter(|(_, bounds)| bounds.contains(&point))
        .max_by(|(a, a_bounds), (b, b_bounds)| {
            depth(a)
                .cmp(&depth(b))
                .then_with(|| area(b_bounds).total_cmp(&area(a_bounds)))
        })
        .map(|(id, _)| id.as_str())
}

impl GuiWindow {
    /// Have `wrapper` report where its only child, widget `id`, is drawn,
    /// while the inspector is open.
    pub(super) fn record(&self, wrapper: Div, id: &str) -> Div {
        let Some(inspector) = &self.inspector else {
            return wrapper;
        };
        let frame = inspector.frame.clone();
        let id = id.to_string();
        wrapper.on_children_prepainted(move |children, window, _| {
            let Some(bounds) = children.first() else {
                return;
            };
            // A widget scrolled out of its parent still has bounds there.
            let shown = bounds.intersect(&window.content_mask().bounds);
            if shown.size.width > px(0.) && shown.size.height > px(0.) {
                frame.borrow_mut().push((id.clone(), shown));
            }
        })
    }

    /// Open the inspector, or close it.
    pub(super) fn toggle_inspector(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.inspector = match self.inspector {
            Some(_) => None,
            None => Some(Inspector::new(window.mouse_position())),
        };
        cx.notify();
    }

    /// Start a frame: the one just drawn becomes what the panel describes.
    pub(super) fn begin_inspector_frame(&mut self) {
        if let Some(inspector) = &mut self.inspector {
            inspector.last = std::mem::take(&mut *inspector.frame.borrow_mut());
        }
    }

    /// Get the panel ready to draw. The session's facts about its widget
    /// are worked out again only for another widget or a changed session.
    /// The log stays at its newest entry while it is scrolled to the
    /// bottom, and goes there when it starts showing something else.
    pub(super) fn prepare_inspector(&mut self) {
        let Some(inspector) = &mut self.inspector else {
            return;
        };
        let target = inspector.target().map(str::to_string);
        let shown = (inspector.shown_scope(), target.clone());
        let log = &inspector.log_scroll;
        let at_bottom = -log.offset().y >= log.max_offset().y - px(2.);
        if at_bottom || inspector.log_shown.as_ref() != Some(&shown) {
            log.scroll_to_bottom();
        }
        inspector.log_shown = Some(shown);
        let Some(id) = target else {
            inspector.facts = None;
            return;
        };
        let fresh = matches!(
            &inspector.facts,
            Some((cached, at, _)) if *cached == id && *at == self.changes
        );
        if !fresh {
            let facts = inspect::widget_facts(&self.session, &id);
            inspector.facts = Some((id, self.changes, facts));
        }
    }

    /// The widget drawn at `point` in the last frame.
    fn widget_at(&self, point: Point<Pixels>) -> Option<String> {
        let inspector = self.inspector.as_ref()?;
        let frame = inspector.frame.borrow();
        hit_test(&frame, point, |id| self.session.ancestors_of(id).len()).map(str::to_string)
    }

    fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let hit = self.widget_at(position);
        let Some(inspector) = &mut self.inspector else {
            return;
        };
        // A redraw can bring a move that goes nowhere; drawing again for it
        // would never stop.
        if inspector.pointer == position && (hit.is_none() || hit == inspector.hovered) {
            return;
        }
        inspector.pointer = position;
        if hit.is_some() {
            inspector.hovered = hit;
        }
        cx.notify();
    }

    /// A mouse press anywhere in the window. An Alt-click on a widget pins
    /// it, or lets it go when it is pinned already.
    ///
    /// # Returns
    ///
    /// Whether the press pinned or unpinned, so nothing else gets it.
    fn pressed(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let hit = self.widget_at(event.position);
        let Some(inspector) = &mut self.inspector else {
            return false;
        };
        inspector.last_click = Some(click_text(event));
        cx.notify();
        if !event.modifiers.alt || hit.is_none() {
            return false;
        }
        inspector.pinned = if inspector.pinned == hit { None } else { hit };
        true
    }

    /// Note a key for the panel, before anything handles it.
    pub(super) fn inspect_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(inspector) = &mut self.inspector {
            let os = cx.platform_info().os;
            inspector.last_key = Some(event.keystroke.unparse(os));
            cx.notify();
        }
    }

    /// A layer over the GUI, drawn after it: the crosshair pointer, the
    /// outline around the widget the panel describes, and the listeners
    /// that follow the pointer.
    pub(super) fn inspector_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let inspector = self.inspector.as_ref()?;
        let frame = inspector.frame.clone();
        let target = inspector.target().map(str::to_string);
        let color = cx.theme().info;
        let view = cx.weak_entity();
        let overlay = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
                // This frame's bounds: every widget has laid out by now.
                let outlined = target.and_then(|id| {
                    frame
                        .borrow()
                        .iter()
                        .find(|(drawn, _)| *drawn == id)
                        .map(|(_, bounds)| *bounds)
                });
                if let Some(bounds) = outlined {
                    window.paint_quad(quad(
                        bounds,
                        px(0.),
                        color.opacity(0.15),
                        px(2.),
                        color,
                        BorderStyle::Solid,
                    ));
                }
                // Window listeners hear the pointer over popups and dialogs
                // too, where the GUI's own elements don't.
                let moved = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moved.update(cx, |this, cx| this.pointer_moved(event.position, cx));
                    }
                });
                let pressed = view;
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let pinned = pressed
                        .update(cx, |this, cx| this.pressed(event, cx))
                        .unwrap_or(false);
                    if pinned {
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        Some(overlay.into_any_element())
    }

    /// The docked panel.
    pub(super) fn inspector_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let inspector = self.inspector.as_ref()?;
        let theme = cx.theme().clone();
        let width = docked_width(window);
        let status = match (&inspector.pinned, &inspector.hovered) {
            (Some(id), _) => format!("Pinned to {id}. Alt-click it to let go."),
            (None, Some(_)) => "Following the pointer. Alt-click a widget to pin it.".into(),
            (None, None) => "Point at a widget. Alt-click one to pin it.".into(),
        };
        let mut sections = Vec::new();
        if let Some(id) = inspector.target() {
            let mut widget = match &inspector.facts {
                Some((cached, _, facts)) if cached == id => facts.clone(),
                _ => inspect::widget_facts(&self.session, id),
            };
            widget.extend(self.control_facts(id, window, cx));
            sections.push((format!("Widget {id}"), widget));
        }
        sections.push((
            "Pointer".into(),
            self.pointer_facts(inspector, inspector.target().unwrap_or(""), window),
        ));
        sections.push(("Window".into(), self.window_facts(inspector, window, cx)));

        let view = cx.weak_entity();
        let header = h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Inspector"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(status),
                    ),
            )
            .child(
                Button::new("gui-inspector-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Close the inspector (F12)")
                    .on_click(move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| this.toggle_inspector(window, cx));
                    }),
            );
        let facts = v_flex()
            .id("gui-inspector-facts")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&inspector.scroll)
            .p_3()
            .gap_3()
            .children(
                sections
                    .into_iter()
                    .map(|(title, facts)| facts_section(title, facts, &theme)),
            );
        let facts_height = (f32::from(window.viewport_size().height) - HEADER_HEIGHT) * FACTS_SHARE;
        // Two scroll areas side by side, not one inside the other, so the
        // wheel never has to pick which one it turns.
        let split = v_resizable("gui-inspector-split")
            .child(
                resizable_panel()
                    .size(px(facts_height))
                    .size_range(px(80.)..px(f32::MAX))
                    .child(facts),
            )
            .child(
                resizable_panel()
                    .size_range(px(100.)..px(f32::MAX))
                    .child(self.log_pane(inspector, &theme, cx)),
            );
        Some(
            v_flex()
                .flex_none()
                .w(width)
                .h_full()
                .border_l_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .text_sm()
                .child(header)
                .child(div().flex_1().min_h_0().child(split))
                .into_any_element(),
        )
    }

    /// The event log: numbered entries, oldest at the top, scrolling on
    /// their own, with a switch between the panel's widget and all.
    fn log_pane(&self, inspector: &Inspector, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let scope = inspector.shown_scope();
        let entries: Vec<&LogEntry> = match (scope, inspector.target()) {
            (LogScope::Widget, Some(id)) => self.events.of(id).collect(),
            _ => self.events.entries().collect(),
        };
        let size = theme.mono_font_size;
        let advance = f32::from(size) * MONO_ADVANCE;
        let seconds = |entry: &LogEntry| format!("{:.3}s", entry.at.as_secs_f64());
        // The last entry has the most digits in both columns.
        let (number_chars, time_chars) = entries.last().map_or((1, 1), |last| {
            (last.seq.to_string().len(), seconds(last).len())
        });
        let column = |chars: usize| px(advance * chars as f32);
        let rows = entries.iter().map(|entry| {
            let text = match (&entry.widget, scope) {
                (Some(id), LogScope::All) => format!("{id}: {}", entry.text),
                _ => entry.text.clone(),
            };
            h_flex()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .flex_none()
                        .w(column(number_chars))
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .child(entry.seq.to_string()),
                )
                .child(
                    div()
                        .flex_none()
                        .w(column(time_chars))
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .child(seconds(entry)),
                )
                .child(div().flex_1().min_w_0().child(text))
        });
        let empty = entries.is_empty().then(|| {
            div()
                .text_color(theme.muted_foreground)
                .child("nothing yet")
        });
        let scopes = TabBar::new("gui-inspector-log-scope")
            .segmented()
            .xsmall()
            .selected_index(match scope {
                LogScope::Widget => 0,
                LogScope::All => 1,
            })
            .child(
                Tab::new()
                    .label("This widget")
                    .disabled(inspector.target().is_none()),
            )
            .child(Tab::new().label("All"))
            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                if let Some(inspector) = &mut this.inspector {
                    inspector.log_scope = if *ix == 0 {
                        LogScope::Widget
                    } else {
                        LogScope::All
                    };
                    cx.notify();
                }
            }));
        v_flex()
            .size_full()
            .border_t_1()
            .border_color(theme.border)
            .px_3()
            .pt_2()
            .pb_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Events"),
                    )
                    .child(scopes),
            )
            .child(
                v_flex()
                    .id("gui-inspector-log")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&inspector.log_scroll)
                    .p_2()
                    .gap_0p5()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius)
                    .bg(theme.background)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(size)
                    .children(rows)
                    .children(empty),
            )
            .into_any_element()
    }

    /// What GPUI knows about the control that draws widget `id`.
    fn control_facts(&self, id: &str, window: &Window, cx: &App) -> Vec<Fact> {
        let Some(w) = self.session.widget(id) else {
            return Vec::new();
        };
        let slot = self.controls.get(id);
        let control = slot.map(|s| &s.control);
        let mut facts = vec![Fact::new("control", control_name(&w.kind, control))];
        let yes = |on: bool| if on { "yes" } else { "no" };
        // The input states have a `focus_handle()` of their own that takes
        // no context, so the trait's is named outright.
        let focus = |control: &dyn Focusable, cx: &App| {
            Fact::new("keyboard", yes(control.focus_handle(cx).is_focused(window)))
        };
        match control {
            Some(Control::Input(state)) => {
                let state = state.read(cx);
                facts.push(Fact::new(
                    "typed",
                    format!("{} characters", state.value().chars().count()),
                ));
                facts.push(focus(state, cx));
            }
            Some(Control::Textarea(state)) => {
                let state = state.read(cx);
                let text = state.value();
                facts.push(Fact::new(
                    "typed",
                    format!(
                        "{} characters on {} lines",
                        text.chars().count(),
                        text.lines().count()
                    ),
                ));
                facts.push(focus(state, cx));
            }
            Some(Control::Select(state)) => {
                let shown = state.read(cx).selected_index(cx);
                facts.push(Fact::new(
                    "picked",
                    shown.map_or_else(|| "nothing".into(), |ix| format!("item {}", ix.row)),
                ));
            }
            Some(Control::Slider(state)) => {
                let value = state.read(cx).value();
                facts.push(Fact::new("handle at", value.start().to_string()));
            }
            Some(Control::Table(state)) => {
                let table = state.read(cx);
                let delegate = table.delegate();
                facts.push(Fact::new(
                    "on screen",
                    format!(
                        "{} rows in {} columns",
                        delegate.source.len(),
                        delegate.columns.len()
                    ),
                ));
                let highlighted = table
                    .selected_row()
                    .map(|row| match delegate.source.get(row) {
                        Some(data_row) => {
                            format!("row {row} on screen, row {data_row} of the data")
                        }
                        None => format!("row {row} on screen"),
                    });
                facts.push(Fact::new(
                    "highlighted",
                    highlighted.unwrap_or_else(|| "nothing".into()),
                ));
                facts.push(focus(table, cx));
            }
            Some(Control::List(state)) => {
                let list = state.read(cx);
                let row = list.selected_index().map(|ix| ix.row);
                facts.push(Fact::new(
                    "highlighted",
                    row.map_or_else(|| "nothing".into(), |row| format!("row {row} on screen")),
                ));
                facts.push(focus(list, cx));
            }
            Some(Control::Tree(tree)) => {
                let selected = tree
                    .state
                    .read(cx)
                    .selected_item()
                    .map(|item| item.id.to_string());
                facts.push(Fact::new(
                    "highlighted",
                    selected.unwrap_or_else(|| "nothing".into()),
                ));
            }
            Some(Control::Preview(_) | Control::Log(_) | Control::Markdown(_)) | None => {}
        }
        if let Some(slot) = slot {
            let drawn = |pushed: u64| {
                if pushed == u64::MAX {
                    "not yet".to_string()
                } else {
                    pushed.to_string()
                }
            };
            facts.push(Fact::new(
                "drawn from",
                format!(
                    "content revision {}, value revision {}",
                    drawn(slot.revision),
                    slot.value_revision
                ),
            ));
        }
        facts
    }

    fn pointer_facts(&self, inspector: &Inspector, id: &str, window: &Window) -> Vec<Fact> {
        let point = inspector.pointer;
        let mut facts = vec![Fact::new("position", point_text(point))];
        let bounds = inspector
            .last
            .iter()
            .find(|(drawn, _)| drawn == id)
            .map(|(_, bounds)| *bounds);
        if let Some(bounds) = bounds {
            if bounds.contains(&point) {
                facts.push(Fact::new(
                    "in the widget",
                    point_text(point - bounds.origin),
                ));
            }
            facts.push(Fact::new(
                "widget at",
                format!(
                    "{}, {} pt",
                    point_text(bounds.origin),
                    size_text(bounds.size.width, bounds.size.height)
                ),
            ));
        }
        let under: Vec<&str> = inspector
            .last
            .iter()
            .filter(|(_, bounds)| bounds.contains(&point))
            .map(|(drawn, _)| drawn.as_str())
            .collect();
        facts.push(Fact::new(
            "widgets here",
            if under.is_empty() {
                "none".into()
            } else {
                under.join(", ")
            },
        ));
        let m = window.modifiers();
        let held: Vec<&str> = [
            (
                m.platform,
                if cfg!(target_os = "macos") {
                    "cmd"
                } else {
                    "super"
                },
            ),
            (m.control, "ctrl"),
            (m.alt, "alt"),
            (m.shift, "shift"),
            (m.function, "fn"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        facts.push(Fact::new(
            "keys held",
            if held.is_empty() {
                "none".into()
            } else {
                held.join("-")
            },
        ));
        facts.push(Fact::new(
            "last key",
            inspector.last_key.clone().map_or_else(
                || "none yet".into(),
                |key| format!("{key} (gui bind takes this name)"),
            ),
        ));
        facts.push(Fact::new(
            "last click",
            inspector
                .last_click
                .clone()
                .unwrap_or_else(|| "none yet".into()),
        ));
        facts
    }

    fn window_facts(&self, inspector: &Inspector, window: &Window, cx: &App) -> Vec<Fact> {
        let theme = cx.theme();
        let viewport = window.viewport_size();
        let title = self
            .session
            .title
            .clone()
            .unwrap_or_else(|| self.settings.title.clone());
        let mut refresh = match self.settings.refresh {
            None => "off".to_string(),
            Some(every) if self.refresh_paused => {
                format!("every {} (paused in the settings)", duration_text(every))
            }
            Some(every) => format!("every {}", duration_text(every)),
        };
        if let (ran @ 1.., Some(last)) = self.events.refreshes() {
            refresh.push_str(&format!(
                "; ran {ran} times, last at {:.3}s: {}",
                last.at.as_secs_f64(),
                last.text
            ));
        }
        let mut keys: Vec<&str> = self
            .chords
            .iter()
            .map(|(_, chord)| chord.as_str())
            .collect();
        keys.dedup();
        let widgets = self.session.app.iter().len();
        vec![
            Fact::new("title", title),
            Fact::new(
                "drawn in",
                if self.in_terminal {
                    "the terminal (gui run --term)"
                } else {
                    "its own window"
                },
            ),
            Fact::new(
                "size",
                format!(
                    "{} pt at {}x scale",
                    size_text(viewport.width, viewport.height),
                    window.scale_factor()
                ),
            ),
            Fact::new(
                "theme",
                format!(
                    "{} ({})",
                    self.settings.theme.name(),
                    if theme.is_dark() { "dark" } else { "light" }
                ),
            ),
            Fact::new(
                "fonts",
                format!(
                    "{} {}px; code {} {}px",
                    theme.font_family,
                    f32::from(theme.font_size),
                    theme.mono_font_family,
                    f32::from(theme.mono_font_size)
                ),
            ),
            Fact::new("--refresh", refresh),
            Fact::new(
                "focused",
                self.session
                    .focused
                    .clone()
                    .unwrap_or_else(|| "nothing yet".into()),
            ),
            Fact::new(
                "hooks running",
                format!(
                    "{}{}",
                    self.hooks_running.0,
                    if self.busy { " (Working… shows)" } else { "" }
                ),
            ),
            Fact::new(
                "bound keys",
                if keys.is_empty() {
                    "none".into()
                } else {
                    keys.join(", ")
                },
            ),
            Fact::new(
                "window keys",
                format!("F12 inspector; {SETTINGS_KEYS} settings"),
            ),
            Fact::new("widgets", widgets.to_string()),
            Fact::new(
                "drawn now",
                format!("{} widgets on screen", inspector.last.len()),
            ),
            Fact::new("directory", self.session.cwd.display().to_string()),
        ]
    }
}

/// The gpui-component element that draws a widget of `kind`.
fn control_name(kind: &Kind, control: Option<&Control>) -> &'static str {
    match kind {
        Kind::Row { .. } => "h_flex",
        Kind::Column { scroll: true, .. } => "v_flex with a scrollbar",
        Kind::Column { .. } => "v_flex",
        Kind::Split { vertical: true, .. } => "v_resizable",
        Kind::Split { .. } => "h_resizable",
        Kind::Tab { .. } => "TabBar",
        Kind::Box { .. } => "GroupBox",
        Kind::Form => "v_form",
        Kind::Label(_) => "styled text",
        Kind::Markdown { .. } => "TextView (Markdown)",
        Kind::Image { .. } => "img",
        Kind::Progress { .. } => "Progress",
        Kind::Separator { .. } => "Separator",
        Kind::Preview {
            line_numbers: true, ..
        } => "uniform_list of numbered lines",
        Kind::Preview { .. } => "list of wrapped lines",
        Kind::Log { .. } => "scrolling div",
        Kind::Chart(o) => match o.kind {
            ChartKind::Bar => "BarChart",
            ChartKind::Line => "LineChart",
            ChartKind::Area => "AreaChart",
            ChartKind::Pie => "PieChart",
        },
        Kind::Button { .. } => "Button",
        Kind::TextBox(_) if matches!(control, Some(Control::Textarea(_))) => "Textarea",
        Kind::TextBox(_) | Kind::Search(_) => "Input",
        Kind::Checkbox { .. } => "Checkbox",
        Kind::Switch { .. } => "Switch",
        Kind::Radio(_) => "RadioGroup",
        Kind::Select(_) => "Select",
        Kind::Slider(_) => "Slider",
        Kind::Table(_) => "DataTable",
        Kind::Tree(_) => "Tree",
        Kind::List(_) => "List",
        Kind::Menu { .. } => "Button with a PopupMenu",
    }
}

/// A titled list of facts: names on the left, values in the code font.
fn facts_section(title: String, facts: Vec<Fact>, theme: &Theme) -> AnyElement {
    let list = facts.into_iter().fold(
        DescriptionList::new()
            .columns(1)
            .bordered(true)
            .label_width(px(LABEL_WIDTH))
            .small(),
        |list, fact| {
            let value = div()
                .font_family(theme.mono_font_family.clone())
                .text_xs()
                .child(SharedString::from(fact.value));
            list.item(fact.name, value.into_any_element(), 1)
        },
    );
    v_flex()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(list)
        .into_any_element()
}

fn point_text(point: Point<Pixels>) -> String {
    format!("{:.0}, {:.0}", f32::from(point.x), f32::from(point.y))
}

fn size_text(width: Pixels, height: Pixels) -> String {
    format!("{:.0} x {:.0}", f32::from(width), f32::from(height))
}

fn click_text(event: &MouseDownEvent) -> String {
    let button = match event.button {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        MouseButton::Navigate(_) => "side",
    };
    let alt = if event.modifiers.alt { " with alt" } else { "" };
    format!(
        "{button} x{} at {}{alt}",
        event.click_count,
        point_text(event.position)
    )
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, point, px, size};

    use super::{Drawn, hit_test};

    fn drawn(id: &str, x: f32, y: f32, w: f32, h: f32) -> (String, Bounds<gpui::Pixels>) {
        (
            id.to_string(),
            Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        )
    }

    #[test]
    fn the_deepest_widget_under_the_pointer_wins() {
        // A split holding a table and a preview, reported children first
        // as the wrappers lay them out.
        let frame: Drawn = vec![
            drawn("table", 0., 0., 100., 200.),
            drawn("preview", 100., 0., 100., 200.),
            drawn("split", 0., 0., 200., 200.),
        ];
        let depth = |id: &str| usize::from(id != "split");

        assert_eq!(
            hit_test(&frame, point(px(150.), px(10.)), depth),
            Some("preview")
        );
        assert_eq!(
            hit_test(&frame, point(px(50.), px(10.)), depth),
            Some("table")
        );
        assert_eq!(hit_test(&frame, point(px(250.), px(10.)), depth), None);
    }

    #[test]
    fn a_child_as_big_as_its_container_still_wins() {
        let frame: Drawn = vec![
            drawn("column", 0., 0., 100., 100.),
            drawn("table", 0., 0., 100., 100.),
        ];
        let depth = |id: &str| usize::from(id == "table");

        assert_eq!(
            hit_test(&frame, point(px(5.), px(5.)), depth),
            Some("table")
        );
    }

    #[test]
    fn of_overlapping_siblings_the_smaller_wins() {
        let frame: Drawn = vec![
            drawn("big", 0., 0., 100., 100.),
            drawn("small", 10., 10., 10., 10.),
        ];

        assert_eq!(
            hit_test(&frame, point(px(15.), px(15.)), |_| 0),
            Some("small")
        );
    }
}
