//! One window: draws a [`Session`] and turns user input into its events.
//!
//! Controls that GPUI keeps state for (text fields, dropdowns, sliders,
//! tables, lists, trees) get an entity when the window opens. The session
//! is the source of truth; each render pushes changes a hook made into
//! those entities (tracked by the session's revision counters), and their
//! events flow back as session [`Event`]s.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::{mpsc as color_channel, oneshot};
use futures::future::{self, Either};
use gpui::base::actions::{Cancel, Confirm};
use gpui::base::{ScrollBounce, Tree as TreeView, TreeEvent};
use gpui::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui::component::calendar::Date as CalendarDate;
use gpui::component::chart::{AreaChart, BarChart, LineChart, PieChart};
use gpui::component::checkbox::Checkbox;
use gpui::component::color_picker::{ColorPickerEvent, ColorPickerState, ColorSelect};
use gpui::component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use gpui::component::form::{field, v_form};
use gpui::component::input::{
    Input, InputEvent, InputState, MaskPattern, NumberInput, Textarea, TextareaState,
};
use gpui::component::kbd::Kbd;
use gpui::component::list::{List, ListEvent, ListItem, ListState};
use gpui::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui::component::notification::Notification;
use gpui::component::progress::Progress;
use gpui::component::radio::RadioGroup;
use gpui::component::scroll::{
    ScrollableElement as _, Scrollbar, ScrollbarAxis, ScrollbarHandle, ScrollbarMode,
};
use gpui::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui::component::separator::Separator;
use gpui::component::slider::{Slider, SliderEvent, SliderState};
use gpui::component::spinner::Spinner;
use gpui::component::switch::Switch;
use gpui::component::tab::{Tab, TabBar};
use gpui::component::table::{DataTable, TableEvent, TableState};
use gpui::component::text::{TextView, TextViewState};
use gpui::component::tree::{TreeItem, TreeState};
use gpui::component::{
    ActiveTheme as _, Disableable as _, IconName, IndexPath, InteractiveElementExt as _,
    Sizable as _, Size as ComponentSize, StyledExt as _, Theme, WindowExt as _, h_flex,
    h_resizable, resizable_panel, v_flex, v_resizable,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable as _,
    Font, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, KeybindingKeystroke, Keystroke, ListAlignment, ListHorizontalSizingBehavior,
    ListOffset, ListState as LinesState, MouseDownEvent, ObjectFit, ParentElement, Pixels, Render,
    ScrollHandle, ScrollStrategy, SharedString, StatefulInteractiveElement as _, StyleRefinement,
    Styled, StyledImage as _, StyledText, Subscription, Task, TextRun, UniformListScrollHandle,
    WeakEntity, Window, canvas, div, img, list, px, relative, uniform_list,
};
use nu_protocol::{Span, Value};
use unicode_width::UnicodeWidthStr as _;

use super::controls::{self, Choice, ItemsDelegate, OnCheck, OnSort, Rows, RowsDelegate};
use super::style;
use crate::model::Session;
use crate::model::hooks::{self, Level, MarkdownPage, Question};
use crate::model::inspect::{self, EventLog};
use crate::model::ls_colors::NameStyles;
use crate::model::paint::{Painted, Spans, Style as TermStyle};
use crate::model::pickers;
use crate::model::saved::{Pick, SavedSettings};
use crate::model::session::{Effect, Event, normalize_chord, slider_value};
use crate::model::size::Size;
use crate::model::text;
use crate::model::theme::ThemeChoice;
use crate::model::tree::{self, TreeNode};
use crate::model::widget::{
    ChartKind, Kind, LabelPlacement, MenuItem, NumberOptions, Variant, Widget,
};
use crate::model::{ansi, syntax};
use crate::runtime::{CallError, CallRequest, Launch, WindowSettings};
use crate::stream::Readers;

mod inspector;

use inspector::{Inspector, docked_width};

/// Key context of the window, for key bindings.
const KEY_CONTEXT: &str = "NuGui";

/// How often the window takes the rows that piped streams produced: about
/// three frames, so a fast stream redraws a table 20 times a second.
const STREAM_TICK: Duration = Duration::from_millis(50);

/// The keys that open the settings, as the settings and the button's
/// tooltip name them: the platform's settings shortcut.
const SETTINGS_KEYS: &str = if cfg!(target_os = "macos") {
    "Cmd-,"
} else {
    "Ctrl-,"
};

/// The font sizes the settings step between, in pixels.
const SETTINGS_FONT_SIZES: std::ops::RangeInclusive<f32> = 8.0..=32.0;

/// The first item of a font picker: the theme's own font.
const DEFAULT_FONT: &str = "Default";

/// A font picker in the settings: installed fonts, [`DEFAULT_FONT`] first.
type FontPicker = Entity<SelectState<SearchableVec<String>>>;

/// Which font a picker sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FontRole {
    /// Labels, tables, buttons and inputs.
    Text,
    /// Previews and logs.
    Mono,
}

/// The event kind a `--refresh` tick gives its hook.
const REFRESH: &str = "refresh";

/// The space between a toast and the edges it sits against.
const TOAST_MARGIN: f32 = 16.;

/// The status bar's height, which a toast sits above.
const STATUS_BAR_ROOM: f32 = 32.;

/// How long a hook runs before the window says it is working. Most hooks
/// finish well inside it, and a popup that flashes is worse than none.
const BUSY_DELAY: Duration = Duration::from_millis(300);

/// GPUI state for one control.
enum Control {
    Input(Entity<InputState>),
    Textarea(Entity<TextareaState>),
    Select(Entity<SelectState<SearchableVec<Choice>>>),
    Slider(Entity<SliderState>),
    Date(Entity<DatePickerState>),
    Color(Entity<ColorPickerState>),
    Table(Entity<TableState<RowsDelegate>>),
    List(Entity<ListState<ItemsDelegate>>),
    Tree(TreeControl),
    Preview(PreviewControl),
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

/// What starts a tree row: an open folder's marker, a closed one's, and a
/// leaf's blank.
const TREE_OPEN: &str = "▾ ";
const TREE_SHUT: &str = "▸ ";
const TREE_LEAF: &str = "  ";

/// How far past the view a preview's wrapped lines are laid out ahead, so
/// scrolling doesn't show them appear.
const PREVIEW_OVERDRAW: f32 = 400.;

/// How many lines of a file preview are colored before its text shows:
/// more than a tall window holds. The rest follow in the background.
const COLORED_FIRST: usize = 150;

/// How many more lines are colored between checks that the preview still
/// wants them, so arrowing past big files doesn't leave them all coloring.
const COLOR_BLOCK: usize = 500;

/// The longest a preview keeps showing its old text while its new text is
/// colored. Past it the new text shows plain, and its colors follow.
const COLOR_WAIT: Duration = Duration::from_millis(100);

/// A tree row's room past its label: the row's own right padding.
const TREE_ROW_END: f32 = 12.;

/// A tree's GPUI state.
struct TreeControl {
    state: Entity<TreeState>,
    colors: TreeColors,
    /// Scrolls all the rows sideways together when a label is wider than
    /// the tree.
    sideways: ScrollHandle,
    /// How wide the open rows draw, kept until rows open, close or change.
    /// A `Cell` can be replaced through the shared reference that rendering
    /// has to the controls.
    width: Cell<Option<RowsWidth>>,
}

/// How wide a tree's open rows draw, in the font they were measured in.
struct RowsWidth {
    family: SharedString,
    size: Pixels,
    width: Pixels,
}

impl TreeControl {
    /// How wide the rows must be for the widest open one to show whole: the
    /// last measure while the rows and the font stay the same.
    fn width(&self, family: &SharedString, size: Pixels, window: &Window, cx: &App) -> Pixels {
        let measured = match self.width.take() {
            Some(last) if last.family == *family && last.size == size => last,
            _ => RowsWidth {
                family: family.clone(),
                size,
                width: self.measure(&gpui::font(family.clone()), size, window, cx),
            },
        };
        let width = measured.width;
        self.width.set(Some(measured));
        width
    }

    fn measure(&self, font: &Font, size: Pixels, window: &Window, cx: &App) -> Pixels {
        let marker = [TREE_OPEN, TREE_SHUT, TREE_LEAF]
            .into_iter()
            .map(|m| label_width(m.into(), None, font, size, window))
            .max()
            .unwrap_or_default();
        let state = self.state.read(cx);
        // `entry` is `None` past the last open row, which ends the walk.
        let widest = (0..)
            .map_while(|ix| state.entry(ix))
            .map(|entry| {
                let item = entry.item();
                let style = self.colors.of(&item.id);
                tree_indent(entry.depth())
                    + label_width(item.label.clone(), style, font, size, window)
            })
            .max()
            .unwrap_or_default();
        // The up-and-down scrollbar covers the rows' right edge.
        widest + marker + px(TREE_ROW_END) + Scrollbar::width()
    }
}

/// How far in a tree row starts, `depth` levels down.
fn tree_indent(depth: usize) -> Pixels {
    px(8. + 14. * depth as f32)
}

/// How wide `label` draws in `font` at `size`, from the byte `style` starts
/// at in that style's weight and slant, as a tree row draws it. A
/// multi-line label is measured as one line, which is never too narrow.
fn label_width(
    label: SharedString,
    style: Option<(usize, TermStyle)>,
    font: &Font,
    size: Pixels,
    window: &Window,
) -> Pixels {
    // Same length in bytes, so `style`'s offset still lines up.
    let label: SharedString = if label.contains('\n') {
        label.replace('\n', " ").into()
    } else {
        label
    };
    let run = |len, font| TextRun {
        len,
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let from = style.map_or(label.len(), |(from, _)| from.min(label.len()));
    let mut runs = Vec::with_capacity(2);
    if from > 0 {
        runs.push(run(from, font.clone()));
    }
    if let Some((_, style)) = style
        && from < label.len()
    {
        let mut styled = font.clone();
        if style.font_style.bold {
            styled.weight = FontWeight::BOLD;
        }
        if style.font_style.italic {
            styled.style = FontStyle::Italic;
        }
        runs.push(run(label.len() - from, styled));
    }
    window
        .text_system()
        .shape_line(label, size, &runs, None)
        .width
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

/// Which session callback a closure result goes to, and what the log says
/// about it once it returns.
enum Pending {
    /// `busy`: a one-off action started it (a click, Enter, a key bind, a
    /// menu item), so the window says when it runs long. Hooks that run per
    /// keystroke, drag step or tick, `--refresh` ones included, stay quiet.
    /// `widget` and `kind` name the event that ran it. `closure` and
    /// `event` are the hook and its event, for a question it asks.
    Hook {
        busy: bool,
        widget: String,
        kind: String,
        closure: nu_protocol::engine::Closure,
        event: Value,
    },
    Source {
        id: String,
        generation: u64,
    },
}

/// A hook waiting its turn ([`Pending::Hook`]): its input is built from
/// its event when it starts.
struct QueuedHook(Pending);

/// What a session revision and theme a [`PaintedText`] was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaintKey {
    revision: u64,
    value_revision: u64,
    dark: bool,
}

/// What a file preview's colors are asked for. Equal requests get equal
/// colors, so a preview whose key changes but whose request doesn't keeps
/// the colors it has or has coming.
#[derive(Debug, Clone, PartialEq)]
struct ColorRequest {
    text: SharedString,
    file: PathBuf,
    dark: bool,
}

/// Colored runs that arrived for a [`ColorRequest`], and the text they cover
/// when it isn't the text asked about: `nu-highlight` sends back its own copy.
type Colors = (Option<String>, Spans);

/// A file preview's coloring, under way or done, and the key its text
/// shows under once colored.
struct Painting {
    key: PaintKey,
    request: ColorRequest,
    /// Since when the preview has shown old text, waiting for new colors.
    since: Instant,
    /// Dropping it stops waiting for the colors.
    _task: Task<Option<()>>,
}

/// A preview's text with its colors, kept until the text or theme changes.
/// Clones share the text, its colors and its line breaks.
#[derive(Clone)]
struct PaintedText {
    key: PaintKey,
    text: SharedString,
    highlights: Rc<[(Range<usize>, HighlightStyle)]>,
    /// Where each line is in `text`. A preview draws only the lines in view.
    lines: Rc<[Range<usize>]>,
    /// The line that takes the most columns, which sets how far numbered
    /// lines scroll sideways.
    widest: usize,
    /// The text is a Markdown file's, which shows rendered.
    markdown: bool,
    /// The file coloring the text has, or is waiting for.
    request: Option<ColorRequest>,
}

impl PaintedText {
    /// `text` drawn plain.
    fn plain(key: PaintKey, text: String) -> Self {
        let lines = line_ranges(&text);
        let widest = lines
            .iter()
            .enumerate()
            .max_by_key(|(_, line)| text[(*line).clone()].width())
            .map_or(0, |(ix, _)| ix);
        Self {
            key,
            text: text.into(),
            highlights: Rc::new([]),
            lines,
            widest,
            markdown: false,
            request: None,
        }
    }

    /// Text that came with its colors (ANSI escapes).
    fn colored(key: PaintKey, painted: Painted, theme: &Theme) -> Self {
        let (text, spans) = painted.into_parts();
        let mut colored = Self::plain(key, text);
        colored.paint(None, &spans, theme);
        colored
    }

    /// What a preview that shows `shown` shows for `painting`'s request
    /// once `colors` arrive for it. `None` colors are still to come: the text
    /// shows plain meanwhile, unless the same words already show in the other
    /// theme's colors, which stay up until these come.
    fn recolored(
        shown: Option<&Self>,
        painting: &Painting,
        colors: Option<Colors>,
        theme: &Theme,
    ) -> Self {
        let request = &painting.request;
        let mut painted = match shown {
            Some(shown)
                if shown.request.as_ref() == Some(request)
                    || (colors.is_none() && !shown.markdown && shown.text == request.text) =>
            {
                shown.clone()
            }
            _ => Self::plain(painting.key, request.text.to_string()),
        };
        if let Some((text, spans)) = colors {
            painted.paint(text, &spans, theme);
        }
        painted.key = painting.key;
        painted.request = Some(request.clone());
        painted
    }

    /// Take colors that arrived for this text: `spans` over `text`, or over
    /// the text already shown when `text` is `None`. The lines are found
    /// again only when the colored text differs from what is shown.
    fn paint(&mut self, text: Option<String>, spans: &Spans, theme: &Theme) {
        if let Some(text) = text
            && self.text.as_ref() != text.as_str()
        {
            *self = Self::plain(self.key, text);
        }
        self.highlights = style::highlights(spans, theme).into();
    }

    /// How many lines there are: at least one.
    fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Line `ix` with its colors. An empty line is drawn as a space, so it
    /// is as tall as the others.
    fn line(&self, ix: usize) -> StyledText {
        let Some(line) = self.lines.get(ix).filter(|line| !line.is_empty()) else {
            return StyledText::new(" ");
        };
        StyledText::new(SharedString::from(&self.text[line.clone()]))
            .with_highlights(self.line_runs(line))
    }

    /// The colored runs on `line`, measured from its start.
    fn line_runs<'a>(
        &'a self,
        line: &'a Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> + 'a {
        // The runs are in order and don't overlap, so the line's start at
        // the first run that ends past the line's start.
        let first = self
            .highlights
            .partition_point(|(run, _)| run.end <= line.start);
        self.highlights[first..]
            .iter()
            .take_while(|(run, _)| run.start < line.end)
            .map(|(run, style)| {
                let from = run.start.max(line.start) - line.start;
                (from..run.end.min(line.end) - line.start, *style)
            })
    }
}

/// Where each line of `text` is, without its `\n` or `\r\n`. A last line
/// break doesn't start one more line, and empty text is one empty line.
fn line_ranges(text: &str) -> Rc<[Range<usize>]> {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut at = 0;
    body.split('\n')
        .map(|line| {
            let shown = line.strip_suffix('\r').unwrap_or(line);
            let range = at..at + shown.len();
            at += line.len() + 1;
            range
        })
        .collect()
}

/// A preview's GPUI state. It draws only the lines in view, so a long file
/// lays out no faster than a short one.
struct PreviewControl {
    /// Scrolls numbered lines, which don't wrap and so are one height.
    numbered: UniformListScrollHandle,
    /// Scrolls wrapped lines, measuring each as it comes into view.
    wrapped: LinesState,
    /// A Markdown file's page, made the first time one shows.
    markdown: Option<Entity<TextViewState>>,
    /// The number of the last scroll request from a hook carried out.
    scrolled: u64,
}

impl PreviewControl {
    /// Start over at the top of `lines` new lines.
    fn restart(&self, lines: usize) {
        ScrollbarHandle::set_offset(&self.numbered, gpui::Point::default());
        self.wrapped.reset(lines);
    }
}

/// A sideways scrollbar over its parent's bottom edge, shown whenever there
/// is more to see sideways: a mouse wheel only scrolls up and down, so the
/// bar is how a mouse reaches the rest.
#[track_caller]
fn sideways_bar<H: ScrollbarHandle + Clone>(handle: &H) -> impl IntoElement {
    div().absolute().inset_0().child(
        Scrollbar::new(handle)
            .axis(ScrollbarAxis::Horizontal)
            .mode(ScrollbarMode::Always)
            .viewport_from_layout(),
    )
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
    /// the list's `Confirm` action, and `row_clicks` holds the click count
    /// of the last mouse press on a list or table. Only Enter and
    /// double-clicks submit, and not a double-click on a check box, which
    /// sets `row_clicks` to 0.
    list_enter: bool,
    row_clicks: usize,
    /// Colored preview text by widget id, and the file coloring each has
    /// under way or done. Replacing a coloring drops its task, so a preview
    /// that moved on to another file stops waiting for the old one.
    painted: HashMap<String, PaintedText>,
    painting: HashMap<String, Painting>,
    /// Hooks waiting for the one running to finish. Hooks run one at a
    /// time, and each gets the state record as the hooks before it left it.
    hook_queue: VecDeque<QueuedHook>,
    /// A hook is running on the call thread.
    hook_running: bool,
    /// The docked page a hook opened, and the session's count it shows.
    panel_page: Option<(u64, Entity<TextViewState>)>,
    /// Hooks the user started that haven't finished, queued ones included.
    /// The busy popup shows once one has run for [`BUSY_DELAY`].
    hooks_running: HookCount,
    busy: bool,
    busy_timer: Option<Task<()>>,
    /// The settings button shows in the status bar.
    settings_button: bool,
    /// The settings stopped `--refresh` from running the hook.
    refresh_paused: bool,
    /// The settings' text and monospace font pickers, made the first time
    /// the settings open.
    font_pickers: Option<(FontPicker, FontPicker)>,
    /// What happened in the window, for the inspector. It is kept from the
    /// start, so opening the inspector shows what led up to it.
    events: EventLog,
    /// The inspector, while it is open (see `inspector_key`).
    inspector: Option<Inspector>,
    /// The key that opens and closes the inspector (`inspector_key` in the
    /// config); `None` if it can't be read, which the config check stops.
    inspector_key: Option<KeybindingKeystroke>,
    /// Counts the times the session may have changed, so the inspector
    /// works out a widget's facts again only then.
    changes: u64,
    /// Keys typed while a hook the user started was queued or running,
    /// sent on once it finishes, so a key after a bind whose hook moves
    /// focus goes where that hook put it.
    held_keys: Vec<Keystroke>,
    /// The last mouse press landed on a page of text (a hook's panel,
    /// Markdown, a preview), which took focus to select from.
    text_pressed: bool,
    /// The window is drawn in the terminal (`gui run --term`).
    in_terminal: bool,
    _subscriptions: Vec<Subscription>,
}

impl GuiWindow {
    /// The view of a window `gui run` opened, drawn in the terminal when
    /// `in_terminal`.
    pub fn new(
        launch: Launch,
        in_terminal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Launch {
            mut session,
            readers,
            settings,
            calls,
            ..
        } = launch;
        let start = session.start();
        let focus = cx.focus_handle();
        let settings_button = settings.settings_button;
        let mut this = Self {
            session,
            inspector_key: super::parse_chord(&settings.inspector_key)
                .map(KeybindingKeystroke::from_keystroke),
            settings,
            calls,
            controls: HashMap::new(),
            focus,
            chords: Vec::new(),
            done: false,
            list_enter: false,
            row_clicks: 0,
            painted: HashMap::new(),
            painting: HashMap::new(),
            hook_queue: VecDeque::new(),
            hook_running: false,
            panel_page: None,
            hooks_running: HookCount::default(),
            busy: false,
            busy_timer: None,
            settings_button,
            refresh_paused: false,
            font_pickers: None,
            events: EventLog::default(),
            inspector: None,
            changes: 0,
            held_keys: Vec::new(),
            text_pressed: false,
            in_terminal,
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

        if this.session.type_colors().has_closures() {
            this.ask_for_colors(cx);
        }

        if let Some(refresh) = this.settings.refresh {
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(refresh).await;
                    let alive = this.update_in(cx, |this, window, cx| {
                        if !this.refresh_paused {
                            this.dispatch(Event::Refresh, window, cx);
                        }
                        !this.done
                    });
                    if !matches!(alive, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }

        if readers.is_live() {
            this.read_streams(readers, window, cx);
        }

        if let Some(path) = this.settings.snapshot.clone() {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(2500))
                    .await;
                // `render_to_image` paints the last frame GPUI drew. A window
                // that isn't in front may not have drawn since it opened, so
                // draw from the current state first. A frame can leave work
                // for after it (a table fitting its columns to the width it
                // was laid out at, split panels settling), so draw once, let
                // that work run between the updates, and draw again. This
                // runs outside the view's own update, because drawing renders
                // the view.
                let _ = cx.update(|window, cx| window.draw(cx).clear(cx));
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
            this.focus_widget(&id, window, cx);
        }
        this.run_effects(start, false, window, cx);
        this
    }

    /// Show the rows of the streams piped into the GUI as they arrive,
    /// checking for them each [`STREAM_TICK`]. Closing the window drops
    /// `readers`, which stops reading.
    fn read_streams(&self, mut readers: Readers, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            while readers.is_live() {
                cx.background_executor().timer(STREAM_TICK).await;
                let mut arrived: Vec<(Vec<String>, Vec<Value>)> = Vec::new();
                readers.poll(Duration::ZERO, |owners, rows| {
                    arrived.push((owners.to_vec(), rows));
                });
                let alive = this.update_in(cx, |this, window, cx| {
                    if this.done {
                        return false;
                    }
                    if !arrived.is_empty() {
                        let effects = arrived
                            .into_iter()
                            .flat_map(|(owners, rows)| this.session.append_rows(&owners, rows))
                            .collect();
                        this.run_effects(effects, false, window, cx);
                        cx.notify();
                    }
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Run `color_config`'s closures for the values drawn with them, in
    /// batches, and redraw as their colors arrive. A value is asked about
    /// the first time it is drawn.
    fn ask_for_colors(&self, cx: &mut Context<Self>) {
        let types = self.session.type_colors().clone();
        let mut wanted = types.watch();
        let calls = self.calls.clone();
        cx.spawn(async move |this, cx| {
            while wanted.next().await.is_some() {
                // Values drawn while the last batch ran come in one batch.
                while wanted.try_recv().is_ok() {}
                let asks = types.take_wanted();
                if asks.is_empty() {
                    continue;
                }
                let (reply, answers) = oneshot::channel();
                let pairs = asks
                    .iter()
                    .map(|ask| (ask.closure.clone(), ask.value.clone()))
                    .collect();
                if calls
                    .send(CallRequest::Colors { asks: pairs, reply })
                    .is_err()
                {
                    break;
                }
                let Ok(answers) = answers.await else {
                    break;
                };
                for (ask, answer) in asks.iter().zip(&answers) {
                    types.answer(ask, answer.as_ref());
                }
                let alive = this.update(cx, |this, cx| {
                    this.redraw_data_widgets(cx);
                    !this.done
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Draw the tables and lists again, as new colors for their values
    /// arrived.
    fn redraw_data_widgets(&mut self, cx: &mut Context<Self>) {
        for slot in self.controls.values() {
            match &slot.control {
                Control::Table(state) => state.update(cx, |_, cx| cx.notify()),
                Control::List(state) => state.update(cx, |_, cx| cx.notify()),
                _ => {}
            }
        }
        cx.notify();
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
            Event::Click(_)
                | Event::Submit(_)
                | Event::Key(_)
                | Event::Menu(..)
                | Event::Check(..)
                | Event::Confirm(_)
        );
        if !self.session.is_finished() && !matches!(event, Event::Refresh) {
            self.events.push(
                inspect::event_widget(&event),
                inspect::describe_event(&self.session, &event),
            );
        }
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
        // Every change to the session is followed by this, effects or not.
        self.changes += 1;
        for effect in effects {
            match effect {
                Effect::Hook { closure, event } => {
                    let (widget, kind) = hooks::event_of(&event).unwrap_or(("", "hook"));
                    let (widget, kind) = (widget.to_string(), kind.to_string());
                    if busy {
                        self.hook_started(cx);
                    }
                    self.hook_queue.push_back(QueuedHook(Pending::Hook {
                        busy,
                        widget,
                        kind,
                        closure,
                        event,
                    }));
                    self.next_hook(window, cx);
                }
                Effect::Source {
                    id,
                    generation,
                    closure,
                    input,
                } => {
                    self.events.push(Some(&id), "closure started".into());
                    self.eval(
                        closure,
                        input,
                        Pending::Source { id, generation },
                        window,
                        cx,
                    )
                }
                Effect::Notify(notice) => {
                    self.events.push(
                        None,
                        format!("{} toast: {}", notice.level.name(), notice.message),
                    );
                    let message = notice.message.clone();
                    let note = match notice.level {
                        Level::Info => Notification::info(message),
                        Level::Success => Notification::success(message),
                        Level::Warning => Notification::warning(message),
                        Level::Error => Notification::error(message),
                    };
                    self.toast(note, window, cx);
                }
                Effect::Focus(id) => {
                    self.events.push(Some(&id), "focused by a hook".into());
                    self.focus_widget(&id, window, cx);
                }
                Effect::Dialog(dialog) => {
                    self.events.push(None, "dialog opened".into());
                    self.open_dialog(dialog, window, cx);
                }
                Effect::Confirm(question) => {
                    self.events
                        .push(None, format!("asked {:?}", question.message));
                    self.ask(question, window, cx);
                }
                Effect::Title(title) => {
                    self.events.push(None, format!("title set to {title:?}"));
                    window.set_window_title(&title)
                }
                Effect::Theme(choice) => {
                    self.events.push(None, format!("{} theme", choice.name()));
                    self.set_theme(choice, window, cx)
                }
                Effect::Close => self.finish(window, cx),
            }
        }
    }

    /// Start the next queued hook, unless one is running. Its state record
    /// is built now, so it sees what the hooks before it did.
    fn next_hook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hook_running || self.session.is_finished() {
            return;
        }
        let Some(QueuedHook(pending)) = self.hook_queue.pop_front() else {
            return;
        };
        let Pending::Hook {
            widget,
            kind,
            closure,
            event,
            ..
        } = &pending
        else {
            return;
        };
        if kind != REFRESH {
            self.events
                .push(Some(widget), format!("{kind} hook started"));
        }
        self.hook_running = true;
        let input = self.session.state_record(Some(event.clone()));
        let closure = closure.clone();
        self.eval(closure, input, pending, window, cx);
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
            if let Pending::Hook { busy, .. } = pending {
                self.hook_running = false;
                if busy {
                    self.hook_finished();
                    if !self.hooks_running.any() {
                        self.release_keys(window, cx);
                    }
                }
            }
            return;
        }
        let started = Instant::now();
        cx.spawn_in(window, async move |this, cx| {
            // The session shows an error as its message.
            let result = result
                .await
                .unwrap_or(Err(CallError::Gone))
                .map_err(|err| err.to_string());
            let _ = this.update_in(cx, |this, window, cx| {
                match pending {
                    Pending::Hook {
                        busy,
                        widget,
                        kind,
                        closure,
                        event,
                    } => {
                        let outcome = hooks::outcome(result);
                        let text = inspect::describe_hook(&kind, &outcome, started.elapsed());
                        if kind == REFRESH {
                            this.events.refreshed(text);
                        } else {
                            this.events.push(Some(&widget), text);
                        }
                        this.hook_running = false;
                        let effects = this.session.apply_outcome(&closure, &event, outcome);
                        // A hook it leads to is counted before this one
                        // counts as finished, so the busy popup stays up
                        // between.
                        this.run_effects(effects, busy, window, cx);
                        if busy {
                            this.hook_finished();
                            if !this.hooks_running.any() {
                                this.release_keys(window, cx);
                            }
                        }
                        this.next_hook(window, cx);
                    }
                    Pending::Source { id, generation } => {
                        let text = inspect::describe_source(&result, started.elapsed());
                        this.events.push(Some(&id), text);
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

    /// Hold a key while a hook the user started is queued or running (see
    /// [`GuiWindow::held_keys`]). The keys that close the window or open
    /// the inspector go through at once.
    fn hold_key(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        // Escape closes the window, or the dialog a hook opened, even while
        // a hook runs.
        let passes = platform_chord(key, "w")
            || (key.key == "escape" && !key.modifiers.modified())
            || self.is_inspector_key(key);
        if !self.hooks_running.any() || passes {
            return;
        }
        cx.stop_propagation();
        self.held_keys.push(key.clone());
    }

    /// Send the held keys on, in order, to where focus is now. A key that
    /// starts another hook holds the ones after it again.
    fn release_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.held_keys.is_empty() {
            return;
        }
        let keys = std::mem::take(&mut self.held_keys);
        window.defer(cx, move |window, cx| {
            for key in keys {
                window.dispatch_keystroke(key, cx);
            }
        });
    }

    fn is_inspector_key(&self, key: &Keystroke) -> bool {
        self.inspector_key
            .as_ref()
            .is_some_and(|k| key.should_match(k))
    }

    /// The inspector's key as this OS writes keys, such as `F12` or `⌃I`.
    fn inspector_key_text(&self, cx: &App) -> String {
        self.inspector_key.as_ref().map_or_else(
            || self.settings.inspector_key.clone(),
            |k| k.display(cx.platform_info().os).to_string(),
        )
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

    /// Escape on a focused table or list, which would take it to clear its
    /// highlight: a bind of `escape` gets it, or else the window closes, as
    /// Escape does over every other widget.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bound = self
            .chords
            .iter()
            .find(|(_, c)| normalize_chord(c) == "escape")
            .map(|(_, c)| c.clone());
        self.dispatch(bound.map_or(Event::Close, Event::Key), window, cx);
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
        // The platform's shortcuts to close the window and open its
        // settings, Escape, and the inspector's key, unless a bind took
        // them. An open dropdown, menu or dialog takes Escape before it
        // gets here, so Escape closes that first.
        let key = &event.keystroke;
        let plain = |name: &str| key.key == name && !key.modifiers.modified();
        if self.is_inspector_key(key) {
            cx.stop_propagation();
            self.toggle_inspector(window, cx);
        } else if plain("escape") || platform_chord(key, "w") {
            cx.stop_propagation();
            self.dispatch(Event::Close, window, cx);
        } else if platform_chord(key, ",") {
            cx.stop_propagation();
            self.open_settings(window, cx);
        } else if self.hand_back_key(key, window, cx) {
            cx.stop_propagation();
        }
    }

    /// A key that reached the window while a page of text has focus, a
    /// hook's panel, a preview or Markdown that was clicked to select from:
    /// the widget used last gets it back, with the key, so the arrows keep
    /// moving a table after a click on the text beside it. Copying and
    /// selecting all stay with the text.
    ///
    /// # Returns
    ///
    /// Whether the key went to that widget.
    fn hand_back_key(&self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if platform_chord(key, "c") || platform_chord(key, "a") {
            return false;
        }
        let in_text = self.text_pressed
            && window
                .focused(cx)
                .is_some_and(|f| f != self.focus && !self.controls_contain(&f, window, cx));
        let Some(handle) = self
            .session
            .focused
            .as_deref()
            .filter(|_| in_text)
            .and_then(|id| self.control_focus(id, cx))
        else {
            return false;
        };
        window.focus(&handle, cx);
        let key = key.clone();
        // Sent once this key's handling is over, to where focus is now.
        window.defer(cx, move |window, cx| {
            window.dispatch_keystroke(key, cx);
        });
        true
    }

    /// Note a press on a page of text, which [`GuiWindow::hand_back_key`]
    /// looks for.
    fn press_text(&mut self, _: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.text_pressed = true;
    }

    /// Whether focus is inside one of the window's focusable controls.
    fn controls_contain(&self, focused: &FocusHandle, window: &Window, cx: &App) -> bool {
        self.controls.keys().any(|id| {
            self.control_focus(id, cx)
                .is_some_and(|h| h == *focused || h.contains(focused, window))
        })
    }

    /// The focus handle of widget `id`'s control, when it takes focus.
    fn control_focus(&self, id: &str, cx: &App) -> Option<FocusHandle> {
        Some(match &self.controls.get(id)?.control {
            Control::Input(state) => state.focus_handle(cx),
            Control::Textarea(state) => state.focus_handle(cx),
            Control::Table(state) => state.focus_handle(cx),
            Control::List(state) => state.focus_handle(cx),
            Control::Select(state) => state.focus_handle(cx),
            Control::Date(state) => state.focus_handle(cx),
            Control::Color(state) => state.focus_handle(cx),
            _ => return None,
        })
    }

    // -----------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------

    /// Draw the window in `choice`'s theme. The theme is the app's, so
    /// other open windows take it too.
    fn set_theme(&mut self, choice: ThemeChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme = choice;
        super::apply_theme(&self.settings, cx);
        window.refresh();
    }

    /// Draw `role`'s text in `font`, or in the theme's own with `None`.
    fn set_font(
        &mut self,
        role: FontRole,
        font: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match role {
            FontRole::Text => self.settings.font = font,
            FontRole::Mono => self.settings.mono_font = font,
        }
        super::apply_theme(&self.settings, cx);
        if role == FontRole::Mono {
            self.remeasure_previews();
        }
        window.refresh();
    }

    /// Have previews measure their wrapped lines again, in a new font.
    fn remeasure_previews(&self) {
        for slot in self.controls.values() {
            if let Control::Preview(control) = &slot.control {
                control.wrapped.remeasure();
            }
        }
    }

    /// Save a pick from the settings for later windows. The file is a few
    /// lines, so it is written here, which keeps picks in the order they
    /// were made; a failure shows as an error toast.
    fn remember(&self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = &self.settings.saved else {
            return;
        };
        if let Err(err) = SavedSettings::remember(path, pick) {
            self.toast(Notification::error(err.to_string()), window, cx);
        }
    }

    /// Show a toast at the bottom right of the GUI: above the status bar
    /// and left of the docked panels, where it covers the least. At the top
    /// it covered the first fields of a form and the panels' headings.
    fn toast(&self, note: Notification, window: &mut Window, cx: &mut Context<Self>) {
        let docked = self.docked_panels();
        // `as f32` converts the count; it is never more than 2.
        let right = docked_width(window, docked) * docked as f32 + px(TOAST_MARGIN);
        let bottom = px(TOAST_MARGIN + STATUS_BAR_ROOM * f32::from(self.has_status_bar()));
        // The margins are the app's, shared by its windows; each toast
        // sets them for the window it shows in.
        let margins = &mut gpui::component::Theme::global_mut(cx).notification.margins;
        margins.right = right;
        margins.bottom = bottom;
        window.push_notification(note.placement(gpui::Anchor::BottomRight), cx);
    }

    /// The settings' font pickers, made the first time: every installed
    /// font, sorted, after [`DEFAULT_FONT`], with the window's own picked.
    fn font_pickers(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (FontPicker, FontPicker) {
        if let Some(pickers) = &self.font_pickers {
            return pickers.clone();
        }
        let mut names: Vec<String> = cx
            .text_system()
            .all_font_names()
            .into_iter()
            // Names starting with a dot are the system's private fonts.
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort_unstable();
        names.dedup();
        names.insert(0, DEFAULT_FONT.to_string());
        let mut picker = |role: FontRole, current: Option<&str>| {
            let selected = current
                .and_then(|font| names.iter().position(|name| name == font))
                .unwrap_or(0);
            let items = SearchableVec::new(names.clone());
            let state = cx.new(|cx| {
                SelectState::new(items, Some(IndexPath::new(selected)), window, cx).searchable(true)
            });
            self._subscriptions.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event: &SelectEvent<SearchableVec<String>>, window, cx| {
                    let SelectEvent::Confirm(choice) = event;
                    let font = choice.clone().filter(|name| name != DEFAULT_FONT);
                    let pick = match role {
                        FontRole::Text => Pick::Font(font.clone()),
                        FontRole::Mono => Pick::MonoFont(font.clone()),
                    };
                    this.set_font(role, font, window, cx);
                    this.remember(pick, window, cx);
                },
            ));
            state
        };
        let text = picker(FontRole::Text, self.settings.font.as_deref());
        let mono = picker(FontRole::Mono, self.settings.mono_font.as_deref());
        self.font_pickers = Some((text.clone(), mono.clone()));
        (text, mono)
    }

    /// Draw text `size` pixels high. Tables measure their columns again at
    /// the new size.
    fn set_font_size(&mut self, size: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.font_size = size;
        super::apply_theme(&self.settings, cx);
        for slot in self.controls.values_mut() {
            if matches!(slot.control, Control::Table(_)) {
                slot.revision = u64::MAX;
            }
        }
        self.remeasure_previews();
        window.refresh();
    }

    /// Open the window's settings, unless a dialog is open already.
    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        self.font_pickers(window, cx);
        let view = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _window, cx| match view.upgrade() {
            Some(view) => dialog
                .title("Settings")
                .w(px(460.))
                .child(settings_panel(&view, cx)),
            None => dialog,
        });
    }

    /// Give widget `id` keyboard focus, for `--focus` and a hook's `focus`.
    fn focus_widget(&self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match self.controls.get(id).map(|s| &s.control) {
            Some(Control::Input(state)) => return state.update(cx, |s, cx| s.focus(window, cx)),
            Some(Control::Textarea(state)) => {
                return state.update(cx, |s, cx| s.focus(window, cx));
            }
            Some(Control::Table(state)) => state.focus_handle(cx),
            Some(Control::List(state)) => state.focus_handle(cx),
            Some(Control::Select(state)) => state.focus_handle(cx),
            Some(Control::Date(state)) => state.focus_handle(cx),
            Some(Control::Color(state)) => state.focus_handle(cx),
            _ => return,
        };
        window.focus(&handle, cx);
    }

    /// Open a hook's dialog, in place of one a hook opened before.
    fn open_dialog(&mut self, dialog: MarkdownPage, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            window.close_dialog(cx);
        }
        let page = cx.new(|cx| TextViewState::markdown(&dialog.markdown, cx));
        let title = dialog.title.map(SharedString::from);
        let height = window.viewport_size().height * 0.6;
        window.open_dialog(cx, move |d, _window, _cx| {
            let d = match &title {
                Some(title) => d.title(title.clone()),
                None => d,
            };
            d.w(px(640.)).child(
                div().h(height).child(
                    TextView::new(&page)
                        .selectable(true)
                        .scrollable(true)
                        .size_full(),
                ),
            )
        });
    }

    /// Ask a hook's question with OK and Cancel. Escape cancels.
    fn ask(&mut self, question: Question, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            window.close_dialog(cx);
        }
        let answer = move |this: WeakEntity<Self>, yes: bool| {
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.dispatch(Event::Confirm(yes), window, cx)
                });
                true
            }
        };
        let this = cx.weak_entity();
        window.open_alert_dialog(cx, move |alert, _window, _cx| {
            let alert = match &question.title {
                Some(title) => alert.title(SharedString::from(title.clone())),
                None => alert,
            };
            alert
                .confirm()
                .description(SharedString::from(question.message.clone()))
                .on_ok(answer(this.clone(), true))
                .on_cancel(answer(this.clone(), false))
        });
    }

    /// The page a hook docked on the right, left of where the inspector
    /// docks. It takes no focus, so keys still go to the GUI.
    fn hook_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some((page, revision)) = self.session.panel() else {
            self.panel_page = None;
            return None;
        };
        // A new view for new text starts at its top, where kept scrolling
        // could leave a short page out of view.
        let view = match &self.panel_page {
            Some((shown, view)) if *shown == revision => view.clone(),
            _ => {
                let view = cx.new(|cx| TextViewState::markdown(&page.markdown, cx));
                self.panel_page = Some((revision, view.clone()));
                view
            }
        };
        let theme = cx.theme().clone();
        let this = cx.weak_entity();
        let header = h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_semibold()
                    .children(page.title.clone()),
            )
            .child(
                Button::new("gui-panel-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Close")
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.session.set_panel(None);
                            cx.notify();
                        });
                    }),
            );
        Some(
            v_flex()
                .flex_none()
                .w(docked_width(window, self.docked_panels()))
                .h_full()
                .border_l_1()
                .border_color(theme.border)
                // The window's own color: inline code is drawn on
                // `secondary`, which would hide it.
                .bg(theme.background)
                .child(header)
                .child(
                    div()
                        .on_any_mouse_down(cx.listener(Self::press_text))
                        .flex_1()
                        .min_h_0()
                        .p_3()
                        .child(
                            TextView::new(&view)
                                .selectable(true)
                                .scrollable(true)
                                .size_full(),
                        ),
                )
                .into_any_element(),
        )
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
                let normalized = normalize_chord(&chord);
                Keystroke::parse_with_os(&normalized, os)
                    .ok()
                    .map(|k| (KeybindingKeystroke::from_keystroke(k), chord))
            })
            .collect()
    }

    // -----------------------------------------------------------------
    // Controls
    // -----------------------------------------------------------------

    /// The field of a `gui number`. It takes only a number's characters,
    /// steps by `--step` with its buttons and the arrow keys, and is brought
    /// back into `--min` and `--max` when it loses focus.
    fn number_input(
        &mut self,
        id: &str,
        opts: &NumberOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let text = self
            .session
            .value(id)
            .and_then(|v| v.coerce_string().ok())
            .unwrap_or_default();
        let fraction = opts.ints.then_some(0);
        let (min, max, step) = (opts.min, opts.max, opts.step);
        let placeholder = opts.placeholder.clone().unwrap_or_default();
        let state = cx.new(|cx| {
            let state = InputState::new(window, cx)
                .mask_pattern(MaskPattern::Number {
                    separator: None,
                    fraction,
                })
                .step(step)
                .placeholder(placeholder)
                .default_value(text);
            let state = match min {
                Some(min) => state.min(min),
                None => state,
            };
            match max {
                Some(max) => state.max(max),
                None => state,
            }
        });
        let wid = id.to_string();
        let opts = opts.clone();
        self._subscriptions.push(cx.subscribe_in(
            &state,
            window,
            move |this, state: &Entity<InputState>, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let text = state.read(cx).value().to_string();
                    let value = pickers::number(&Value::string(text, Span::unknown()), &opts);
                    this.dispatch(Event::Change(wid.clone(), value), window, cx);
                }
                InputEvent::PressEnter { .. } => {
                    this.dispatch(Event::Submit(wid.clone()), window, cx)
                }
                InputEvent::Focus => this.dispatch(Event::Focus(wid.clone()), window, cx),
                _ => {}
            },
        ));
        state
    }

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
                                InputEvent::Focus => {
                                    this.dispatch(Event::Focus(wid.clone()), window, cx)
                                }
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
                                InputEvent::Focus => {
                                    this.dispatch(Event::Focus(wid.clone()), window, cx)
                                }
                                _ => {}
                            }
                        },
                    ));
                    Control::Input(state)
                }
                Kind::Select(_) => {
                    let items = Choice::all(self.item_texts(&w));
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
                              event: &SelectEvent<SearchableVec<Choice>>,
                              window,
                              cx| {
                            let SelectEvent::Confirm(index) = event;
                            this.dispatch(Event::Highlight(wid.clone(), *index), window, cx);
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
                Kind::Number(opts) => {
                    let state = self.number_input(&id, opts, window, cx);
                    Control::Input(state)
                }
                Kind::Date(opts) => {
                    let day = opts.value.as_ref().and_then(civil_day);
                    let state = cx.new(|cx| {
                        let mut state = DatePickerState::new(window, cx).date_format("%Y-%m-%d");
                        if let Some(day) = day {
                            state.set_date(day, window, cx);
                        }
                        state
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this, _state, event: &DatePickerEvent, window, cx| {
                            let DatePickerEvent::Change(picked) = event;
                            let value = picked
                                .start()
                                .and_then(|d| {
                                    let d = d.date();
                                    pickers::local_midnight(
                                        i32::from(d.year()),
                                        d.month().unsigned_abs().into(),
                                        d.day().unsigned_abs().into(),
                                    )
                                })
                                .unwrap_or_else(|| Value::nothing(Span::unknown()));
                            this.dispatch(Event::Change(wid.clone(), value), window, cx);
                        },
                    ));
                    Control::Date(state)
                }
                Kind::Color(opts) => {
                    let color = opts.value.as_deref().and_then(style::hex_color);
                    let state = cx.new(|cx| {
                        let state = ColorPickerState::new(window, cx);
                        match color {
                            Some(color) => state.default_value(color),
                            None => state,
                        }
                    });
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this, state, event: &ColorPickerEvent, window, cx| {
                            let ColorPickerEvent::Change(picked) = event;
                            if let Some(color) = picked.and_then(style::repicked) {
                                state.update(cx, |s, cx| s.set_value(color, window, cx));
                            }
                            let span = Span::unknown();
                            let value = picked.map(style::hex_of).map_or_else(
                                || Value::nothing(span),
                                |hex| Value::string(hex, span),
                            );
                            this.dispatch(Event::Change(wid.clone(), value), window, cx);
                        },
                    ));
                    Control::Color(state)
                }
                Kind::Table(opts) => {
                    let on_check = self.on_check(&id, cx);
                    let on_sort = self.on_sort(&id, cx);
                    let multi = opts.multi;
                    let colors = self.session.file_colors().cloned();
                    let types = self.session.type_colors().clone();
                    let state = cx.new(|cx| {
                        let mut rows = RowsDelegate::new(multi, Some(on_check), colors, types);
                        rows.on_sort = Some(on_sort);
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
                                    // A row a hook selected comes back as
                                    // if the user picked it; it's no news.
                                    if this.session.selection(&wid).highlight != s {
                                        this.dispatch(Event::Highlight(wid.clone(), s), window, cx);
                                    }
                                }
                                TableEvent::DoubleClickedRow(ix) => {
                                    let s = source(*ix, cx);
                                    this.dispatch(Event::Highlight(wid.clone(), s), window, cx);
                                    if this.row_clicks >= 2 {
                                        this.dispatch(Event::Submit(wid.clone()), window, cx);
                                    }
                                }
                                // Only a drag or a double-click on a column
                                // edge sends this.
                                TableEvent::ColumnWidthsChanged(widths) => {
                                    let widths: Vec<f32> =
                                        widths.iter().map(|w| f32::from(*w)).collect();
                                    state.update(cx, |t, _| {
                                        t.delegate_mut().set_user_widths(&widths)
                                    });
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
                    let types = self.session.type_colors().clone();
                    let state = cx.new(|cx| {
                        ListState::new(
                            ItemsDelegate::new(multi, Some(on_check), colors, types),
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
                                    if enter || this.row_clicks >= 2 {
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
                    // Opening or closing a folder changes which rows show.
                    let wid = id.clone();
                    self._subscriptions.push(cx.subscribe(
                        &state,
                        move |this, _, _: &TreeEvent, _| {
                            if let Some(Slot {
                                control: Control::Tree(tree),
                                ..
                            }) = this.controls.get(&wid)
                            {
                                tree.width.set(None);
                            }
                        },
                    ));
                    Control::Tree(TreeControl {
                        state,
                        colors,
                        sideways: ScrollHandle::new(),
                        width: Cell::new(None),
                    })
                }
                Kind::Log { .. } => Control::Log(ScrollHandle::new()),
                Kind::Preview { .. } => Control::Preview(PreviewControl {
                    numbered: UniformListScrollHandle::new(),
                    wrapped: LinesState::new(0, ListAlignment::Top, px(PREVIEW_OVERDRAW)),
                    markdown: None,
                    scrolled: 0,
                }),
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
            move |source: usize, _drawn_on: bool, window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    // A quick tick and untick is a double-click to the table
                    // or list under the box; it must not submit.
                    this.row_clicks = 0;
                    // The box doesn't take focus when pressed; its table or
                    // list does, so keys go there next.
                    this.focus_widget(&id, window, cx);
                    this.toggle_check(&id, source, window, cx);
                });
            },
        )
    }

    /// Tick row `source` of a `--multi` table or list, or untick it. The
    /// session's ticks decide which, not the box as last drawn: a second
    /// click can come before the box is drawn again.
    fn toggle_check(
        &mut self,
        id: &str,
        source: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = !self.session.selection(id).checked.contains(&source);
        self.dispatch(Event::Check(id.to_string(), source, on), window, cx);
    }

    /// Space on a focused `--multi` table or list ticks its highlighted
    /// row, unless a bind takes Space.
    ///
    /// # Returns
    ///
    /// Whether the key ticked a row, so it goes no further.
    fn tick_on_space(
        &mut self,
        id: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = &event.keystroke;
        if key.key != "space" || key.modifiers.modified() {
            return false;
        }
        let multi = match self.session.widget(id).map(|w| &w.kind) {
            Some(Kind::Table(o)) => o.multi,
            Some(Kind::List(o)) => o.multi,
            _ => false,
        };
        let bound = self.chords.iter().any(|(k, _)| key.should_match(k));
        let Some(row) = self
            .session
            .selection(id)
            .highlight
            .filter(|_| multi && !bound)
        else {
            return false;
        };
        self.toggle_check(id, row, window, cx);
        true
    }

    /// What a table's header does when it is sorted: tell the session,
    /// which sorts the rows the table shows.
    fn on_sort(&self, id: &str, cx: &mut Context<Self>) -> OnSort {
        let weak = cx.weak_entity();
        let id = id.to_string();
        std::rc::Rc::new(move |sort, window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                this.dispatch(Event::Sort(id.clone(), sort), window, cx)
            });
        })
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
                    let items = Choice::all(self.item_texts(&widget));
                    let selected = selection.highlight.map(IndexPath::new);
                    state.update(cx, |s, cx| {
                        if rows_changed {
                            s.set_items(SearchableVec::new(items), window, cx);
                        }
                        s.set_selected_index(selected, window, cx);
                    });
                }
                Control::Date(state) if value_changed => {
                    let day = self.session.value(&id).and_then(civil_day);
                    state.update(cx, |s, cx| {
                        s.set_date(CalendarDate::Single(day), window, cx)
                    });
                }
                Control::Color(state) if value_changed => {
                    let color = style::hex_color(&text_value);
                    state.update(cx, |s, cx| match color {
                        Some(color) => s.set_value(color, window, cx),
                        None => s.clear_value(window, cx),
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
                    let sort = self.session.sort(&id).cloned();
                    state.update(cx, |t, cx| {
                        let d = t.delegate_mut();
                        d.set_sort(sort);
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
                        // The check boxes are drawn from `checked`.
                        cx.notify();
                        let position = selection
                            .highlight
                            .and_then(|h| t.delegate().position_of(h));
                        if t.selected_row() != position {
                            match position {
                                Some(p) => {
                                    t.set_selected_row(p, cx);
                                    t.scroll_to_row(p, cx);
                                }
                                // The ClearSelection this emits is ignored.
                                None => t.clear_selection(cx),
                            }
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
                        if value_changed {
                            l.scroll_to_selected_item(window, cx);
                        }
                        cx.notify();
                    });
                }
                Control::Tree(TreeControl {
                    state,
                    colors,
                    width,
                    ..
                }) if rows_changed => {
                    width.set(None);
                    let tree::Filtered { nodes, open } = self.session.tree(&id);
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
                    let open: HashSet<&str> = open.iter().map(String::as_str).collect();
                    let lone_root = nodes.len() == 1;
                    let items: Vec<TreeItem> = nodes
                        .iter()
                        .map(|n| tree_item(n, lone_root, &open))
                        .collect();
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
                let wrapper = div().flex().flex_col().flex_1().min_h_0().min_w_0();
                let shown = self.shown_tab(&tabs).map(|(tab, _)| tab.id.clone());
                let wrapper = match shown {
                    Some(id) => self.record(wrapper, &id),
                    None => wrapper,
                };
                out.push(wrapper.child(el).into_any_element());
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
        self.record(wrapper, &w.id).child(el).into_any_element()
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
            // gpui-component's GroupBox, drawn here: its children sit in a
            // slot that never grows, so a table or preview inside got no
            // height.
            Kind::Box { title } => v_flex()
                .w_full()
                .when(w.fills(), |d| d.h_full())
                .gap_3()
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .line_height(relative(1.25))
                        .child(SharedString::from(title.clone())),
                )
                .child(
                    v_flex()
                        .when(w.fills(), |d| d.flex_1().min_h_0())
                        .p_4()
                        .gap_2()
                        .border_1()
                        .border_color(theme.border)
                        .rounded(theme.radius)
                        .text_color(theme.group_box_foreground)
                        .children(self.render_children(&w.children, true, window, cx)),
                )
                .into_any_element(),
            Kind::Form => {
                let mut form = v_form();
                for child in w.children.clone() {
                    let label = form_label(&child);
                    let el = self.render_widget(&child, window, cx);
                    let el = self.record(div().w_full(), &child.id).child(el);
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
                if let Some(c) = w.color.map(|c| style::color(c, &theme)) {
                    el = el.text_color(c);
                }
                el.into_any_element()
            }
            Kind::Markdown { .. } => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Markdown(state)) => div()
                    .on_any_mouse_down(cx.listener(Self::press_text))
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
                    .child(
                        div().flex_1().child(
                            Progress::new(SharedString::from(id))
                                .value((fraction * 100.0) as f32)
                                .when_some(w.color, |p, c| p.color(style::color(c, &theme))),
                        ),
                    )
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
                let painted = self.paint_preview(&id, cx);
                self.scroll_preview(&id, painted.line_count());
                div()
                    .size_full()
                    .on_any_mouse_down(cx.listener(Self::press_text))
                    .child(self.text_pane(&id, &painted, *line_numbers, pending, &theme))
                    .into_any_element()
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
            Kind::Chart(opts) => {
                let color = w.color.map(|c| style::color(c, &theme));
                self.render_chart(&id, opts, color, &theme)
            }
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
                button = match (w.color, variant) {
                    // A tint, as the danger button has: the color at a fifth
                    // behind text in it, and stronger under the pointer.
                    (Some(c), _) => {
                        let c = style::color(c, &theme);
                        button.custom(
                            ButtonCustomVariant::new(cx)
                                .color(c)
                                .foreground(c)
                                .hover(c.opacity(0.3))
                                .active(c.opacity(0.4)),
                        )
                    }
                    (None, Variant::Default) => button,
                    (None, Variant::Primary) => button.primary(),
                    (None, Variant::Danger) => button.danger(),
                    (None, Variant::Ghost) => button.ghost(),
                    (None, Variant::Outline) => button.outline(),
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
                        .when_some(w.color, |s, c| s.color(style::color(c, &theme)))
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
            Kind::Number(_) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Input(state)) => NumberInput::new(state)
                    .disabled(w.disabled)
                    .into_any_element(),
                _ => div().into_any_element(),
            },
            Kind::Date(opts) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Date(state)) => DatePicker::new(state)
                    .placeholder(opts.placeholder.clone().unwrap_or_default())
                    .disabled(w.disabled)
                    .into_any_element(),
                _ => div().into_any_element(),
            },
            Kind::Color(_) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Color(state)) if w.disabled => {
                    disabled_color(state.read(cx).value(), &theme)
                }
                Some(Control::Color(state)) => ColorSelect::new(state).into_any_element(),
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
                        .capture_action(cx.listener(|this, _: &Cancel, window, cx| {
                            cx.stop_propagation();
                            this.escape(window, cx);
                        }))
                        .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, _, _| {
                            this.row_clicks = ev.click_count;
                        }))
                        .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                            if ev.keystroke.key == "enter" && !ev.keystroke.modifiers.modified() {
                                cx.stop_propagation();
                                this.dispatch(Event::Submit(wid.clone()), window, cx);
                            } else if this.tick_on_space(&wid, ev, window, cx) {
                                cx.stop_propagation();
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
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .child(DataTable::new(state).stripe(true).bordered(true).with_size(
                                    ComponentSize::Size(px(style::table_row_height(
                                        self.settings.font_size,
                                    ))),
                                ))
                                .child(fit_columns(state.clone())),
                        )
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::List(_) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::List(state)) => {
                    let wid = id.clone();
                    div()
                        .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                            if this.tick_on_space(&wid, ev, window, cx) {
                                cx.stop_propagation();
                            }
                        }))
                        // Each input resets the other's mark: the list can swallow
                        // an Enter without confirming (nothing selected), and that
                        // must not turn the next single click into a submit.
                        .capture_action(cx.listener(|this, _: &Confirm, _, _| {
                            this.list_enter = true;
                            this.row_clicks = 0;
                        }))
                        .capture_action(cx.listener(|this, _: &Cancel, window, cx| {
                            cx.stop_propagation();
                            this.escape(window, cx);
                        }))
                        .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, _, _| {
                            this.list_enter = false;
                            this.row_clicks = ev.click_count;
                        }))
                        .size_full()
                        .border_1()
                        .border_color(theme.border)
                        .rounded(theme.radius)
                        .child(List::new(state))
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::Tree(opts) => match self.controls.get(&id).map(|s| &s.control) {
                Some(Control::Tree(control)) => {
                    let width =
                        control.width(&theme.font_family, px(self.settings.font_size), window, cx);
                    let state = &control.state;
                    let rows = state.read(cx).scroll_handle().clone();
                    let colors = control.colors.clone();
                    let backdrop = style::Backdrop::new(style::Surface::ListRow, &theme);
                    // Room below the last row, so the sideways bar never
                    // covers it.
                    let mut list_style = StyleRefinement::default()
                        .flex_grow_1()
                        .size_full()
                        .pb(Scrollbar::width());
                    // A sideways swipe moves the rows sideways only, not also up
                    // or down.
                    list_style.restrict_scroll_to_axis = Some(true);
                    let tree = TreeView::new(state)
                        .item(move |ix, entry, entry_state, _window, cx| {
                            let marker = match (entry.is_folder(), entry.is_expanded()) {
                                (true, true) => TREE_OPEN,
                                (true, false) => TREE_SHUT,
                                (false, _) => TREE_LEAF,
                            };
                            let item = entry.item();
                            let (from, label_style) = colors
                                .of(&item.id)
                                .map_or((0, None), |(at, s)| (at, Some(s)));
                            ListItem::new(ix)
                                .selected(entry_state.is_selected())
                                .pl(tree_indent(entry.depth()))
                                .child(h_flex().child(marker).child(style::styled_from(
                                    item.label.to_string(),
                                    from,
                                    label_style,
                                    cx.theme(),
                                    &backdrop,
                                )))
                                .into_any_element()
                        })
                        .list_style(list_style)
                        .relative()
                        .size_full();
                    v_flex()
                        .size_full()
                        .gap_1()
                        .when_some(opts.title.clone(), |d, t| {
                            d.child(div().font_semibold().child(t))
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("tree-{id}")))
                                .flex_1()
                                .min_h_0()
                                .border_1()
                                .border_color(theme.border)
                                .rounded(theme.radius)
                                .child(
                                    div()
                                        .id("sideways")
                                        .size_full()
                                        .overflow_x_scroll()
                                        .lock_scroll_axis()
                                        .track_scroll(&control.sideways)
                                        .child(
                                            div()
                                                .flex_none()
                                                .h_full()
                                                .min_w_full()
                                                .w(width)
                                                .child(ScrollBounce::new("bounce", &rows, tree)),
                                        ),
                                )
                                // Both bars sit on the frame, not in what scrolls
                                // sideways, so the up-and-down one stays at the
                                // right edge.
                                .vertical_scrollbar(&rows)
                                .child(sideways_bar(&control.sideways)),
                        )
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Kind::Menu { .. } => div().into_any_element(),
        }
    }

    /// How many panels are docked to the right of the GUI: a hook's and
    /// the inspector.
    fn docked_panels(&self) -> usize {
        usize::from(self.session.panel().is_some()) + usize::from(self.inspector.is_some())
    }

    /// The window's width less the panels docked to the right of the GUI.
    fn gui_width(&self, window: &Window) -> f32 {
        let docked = self.docked_panels();
        // `as f32` converts the count; it is never more than 2.
        f32::from(window.viewport_size().width)
            - docked as f32 * f32::from(docked_width(window, docked))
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
        let total = if vertical {
            f32::from(window.viewport_size().height) - 80.0
        } else {
            self.gui_width(window) - 32.0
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
            // A multi-line textbox fills its panel; elsewhere it is as tall
            // as its rows, so a form doesn't stretch.
            let el = match self.controls.get(&child.id).map(|s| &s.control) {
                Some(Control::Textarea(state)) => Textarea::new(state)
                    .disabled(child.disabled)
                    .h_full()
                    .into_any_element(),
                _ => self.render_widget(child, window, cx),
            };
            let mut panel = resizable_panel()
                .size_range(px(60.)..px(f32::MAX))
                .child(self.record(div().size_full().p_1(), &child.id).child(el));
            if !sizes.is_empty() && i < last {
                panel = panel.size(px(px_sizes[i]));
            }
            group = group.child(panel);
        }
        group.into_any_element()
    }

    /// The tab a run of neighbouring tabs shows, and its index.
    fn shown_tab<'a>(&self, tabs: &'a [Widget]) -> Option<(&'a Widget, usize)> {
        let bar = self.session.tab_group_of(&tabs.first()?.id);
        let page = self.session.page(&bar).min(tabs.len() - 1);
        tabs.get(page).map(|tab| (tab, page))
    }

    fn render_tabs(
        &mut self,
        tabs: &[Widget],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((shown, page)) = self.shown_tab(tabs) else {
            return div().into_any_element();
        };
        let children = shown.children.clone();
        let bar = self.session.tab_group_of(&shown.id);
        let titles: Vec<String> = tabs
            .iter()
            .map(|t| match &t.kind {
                Kind::Tab { title } => title.clone(),
                _ => t.id.clone(),
            })
            .collect();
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

    /// Preview `id`'s frame: a Markdown file's page, or the lines in view,
    /// numbered when `numbered`, and muted while `pending`.
    fn text_pane(
        &self,
        id: &str,
        painted: &PaintedText,
        numbered: bool,
        pending: bool,
        theme: &gpui::component::Theme,
    ) -> AnyElement {
        let frame = div()
            .id(SharedString::from(id.to_string()))
            .size_full()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .when(pending, |d| d.text_color(theme.muted_foreground));
        let control = match self.controls.get(id).map(|s| &s.control) {
            Some(Control::Preview(control)) if !(pending && painted.text.is_empty()) => control,
            _ => return frame.p_2().child("loading…").into_any_element(),
        };
        if painted.markdown
            && let Some(page) = &control.markdown
        {
            return frame
                .p_2()
                .child(
                    TextView::new(page)
                        .selectable(true)
                        .scrollable(true)
                        .size_full(),
                )
                .into_any_element();
        }
        let frame = frame
            .font_family(theme.mono_font_family.clone())
            .text_size(theme.mono_font_size);
        let lines = painted.clone();
        if !numbered {
            let rows = list(control.wrapped.clone(), move |ix, _, _| {
                div().w_full().child(lines.line(ix)).into_any_element()
            })
            .p_2()
            .size_full();
            return frame
                .child(rows)
                .vertical_scrollbar(&control.wrapped)
                .into_any_element();
        }
        let digits = painted.line_count().ilog10() as usize + 1;
        let muted = theme.muted_foreground;
        let rows = uniform_list("lines", painted.line_count(), move |range, _, _| {
            range
                .map(|ix| {
                    h_flex()
                        .gap_3()
                        .whitespace_nowrap()
                        .child(
                            div()
                                .text_color(muted)
                                .child(SharedString::from(format!("{:>digits$}", ix + 1))),
                        )
                        .child(lines.line(ix))
                })
                .collect()
        })
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(Some(painted.widest))
        .track_scroll(&control.numbered)
        .p_2()
        // Room below the last line, so the sideways bar never covers it.
        .pb(Scrollbar::width())
        .size_full();
        frame
            .child(rows)
            .vertical_scrollbar(&control.numbered)
            .child(sideways_bar(&control.numbered))
            .into_any_element()
    }

    /// What preview `id` shows, colored. ANSI escapes in the text give its
    /// colors. Without them, the text of a file is highlighted by its
    /// syntax off the UI thread, so a big file never holds up a frame;
    /// Nushell files go to the shell's `nu-highlight`, which bat's grammars
    /// lack and which knows the user's `color_config`. A Markdown file shows
    /// rendered instead.
    fn paint_preview(&mut self, id: &str, cx: &mut Context<Self>) -> PaintedText {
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
        if self.painting.get(id).is_some_and(|p| p.key == key) {
            return self.shown_while_coloring(id, key);
        }
        let text = self.session.text(id);
        let file = self.session.preview_file(id);
        // Replacing or removing the coloring under way for the old text
        // drops it, and the shell then skips its `nu-highlight` request.
        let painted = if file.as_deref().is_some_and(text::is_markdown) {
            self.painting.remove(id);
            self.show_markdown(id, &text, cx);
            PaintedText {
                markdown: true,
                ..PaintedText::plain(key, text)
            }
        } else if let Some(colored) = ansi::parse(&text) {
            self.painting.remove(id);
            PaintedText::colored(key, colored, cx.theme())
        } else if let Some(file) = file {
            let request = ColorRequest {
                text: text.into(),
                file,
                dark: key.dark,
            };
            return self.color_file(id, key, request, cx);
        } else {
            self.painting.remove(id);
            PaintedText::plain(key, text)
        };
        self.show_painted(id, painted.clone());
        painted
    }

    /// Show `painted` in preview `id`, from the top when its text is new.
    fn show_painted(&mut self, id: &str, painted: PaintedText) {
        let same_text = self
            .painted
            .get(id)
            .is_some_and(|old| old.text == painted.text);
        if !same_text
            && let Some(Control::Preview(control)) = self.controls.get(id).map(|s| &s.control)
        {
            control.restart(painted.line_count());
        }
        self.painted.insert(id.to_string(), painted);
    }

    /// What preview `id` shows while the colors for its new text, under
    /// `key`, are on the way: what it showed before, or nothing at first.
    /// Plain text there would flash as its colors land.
    fn shown_while_coloring(&self, id: &str, key: PaintKey) -> PaintedText {
        self.painted
            .get(id)
            .cloned()
            .unwrap_or_else(|| PaintedText::plain(key, String::new()))
    }

    /// Whether preview `id` still shows old text while its new text waits
    /// for colors.
    fn waiting_for_colors(&self, id: &str) -> bool {
        self.painting
            .get(id)
            .is_some_and(|p| self.painted.get(id).is_none_or(|shown| shown.key != p.key))
    }

    /// Carry out a hook's newest request to scroll preview `id`, after
    /// [`GuiWindow::paint_preview`] has put new text at the top: the line
    /// goes to the middle of the pane where it can.
    fn scroll_preview(&mut self, id: &str, lines: usize) {
        // The request is for the new text, which shows once colored.
        if self.waiting_for_colors(id) {
            return;
        }
        let Some((line, request)) = self.session.scroll(id) else {
            return;
        };
        let Some(Slot {
            control: Control::Preview(control),
            ..
        }) = self.controls.get_mut(id)
        else {
            return;
        };
        if control.scrolled == request || lines == 0 {
            return;
        }
        control.scrolled = request;
        let ix = line.min(lines) - 1;
        control.numbered.scroll_to_item(ix, ScrollStrategy::Center);
        // Wrapped lines not drawn yet have no height, which would place the
        // line from wrong offsets; the top is the one place `scroll_to` finds
        // exactly.
        control.wrapped.scroll_to(ListOffset {
            item_ix: ix,
            offset_in_item: px(0.),
        });
    }

    /// Show `text` as preview `id`'s Markdown page.
    fn show_markdown(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        let Some(Slot {
            control: Control::Preview(control),
            ..
        }) = self.controls.get_mut(id)
        else {
            return;
        };
        match &control.markdown {
            Some(page) => page.update(cx, |page, cx| page.set_text(text, cx)),
            None => {
                let text = text.to_string();
                control.markdown = Some(cx.new(|cx| TextViewState::markdown(&text, cx)));
            }
        }
    }

    /// Show preview `id`'s file text under `key` with the colors `request`
    /// asks for. Colors already done or under way for the same request are
    /// kept. Otherwise they are made in the background, and the preview
    /// keeps what it showed until the lines in view are colored, or until
    /// [`COLOR_WAIT`] passes.
    fn color_file(
        &mut self,
        id: &str,
        key: PaintKey,
        request: ColorRequest,
        cx: &mut Context<Self>,
    ) -> PaintedText {
        if let Some(painting) = self.painting.get_mut(id)
            && painting.request == request
        {
            painting.key = key;
            if let Some(shown) = self.painted.get_mut(id)
                && shown.request.as_ref() == Some(&request)
            {
                shown.key = key;
            }
            return self.shown_while_coloring(id, key);
        }
        // Waiting on one file after another counts from the first, so
        // arrowing through files still shows them.
        let since = match self.painting.get(id) {
            Some(old) if self.waiting_for_colors(id) => old.since,
            _ => Instant::now(),
        };
        // The same words in the other theme's colors stay up meanwhile.
        if let Some(shown) = self.painted.get_mut(id)
            && !shown.markdown
            && shown.text == request.text
        {
            shown.key = key;
        }
        let task = self.start_coloring(id, &request, since, cx);
        self.painting.insert(
            id.to_string(),
            Painting {
                key,
                request,
                since,
                _task: task,
            },
        );
        self.shown_while_coloring(id, key)
    }

    /// Color `request`'s text in the background and show preview `id`'s
    /// new text as its colors come: the lines in view first, then the
    /// rest. When they are slower than what is left of [`COLOR_WAIT`] since
    /// `since`, the text shows plain until they come.
    fn start_coloring(
        &self,
        id: &str,
        request: &ColorRequest,
        since: Instant,
        cx: &mut Context<Self>,
    ) -> Task<Option<()>> {
        let (sender, mut colors) = color_channel::unbounded::<Colors>();
        let nushell = request
            .file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("nu") || ext.eq_ignore_ascii_case("nuon"));
        let coloring: Task<Option<()>> = if nushell {
            let (reply, result) = oneshot::channel();
            let asked = self.calls.send(CallRequest::Highlight {
                source: request.text.to_string(),
                reply,
            });
            match asked {
                Ok(()) => cx.background_spawn(async move {
                    let (text, spans) = ansi::parse(&result.await.ok()?.ok()?)?.into_parts();
                    sender.unbounded_send((Some(text), spans)).ok()
                }),
                // With no shell to ask, the dropped sender shows the text plain.
                Err(_) => Task::ready(None),
            }
        } else {
            let first = COLORED_FIRST + self.unscrolled_line(id);
            let ColorRequest { text, file, dark } = request.clone();
            cx.background_spawn(async move {
                let mut coloring = syntax::Coloring::new(&text, &file, dark)?;
                // A file that is all in view goes in one piece.
                if coloring.advance(first)? {
                    sender
                        .unbounded_send((None, coloring.spans().clone()))
                        .ok()?;
                    while coloring.advance(COLOR_BLOCK)? {
                        if sender.is_closed() {
                            return None;
                        }
                    }
                }
                sender.unbounded_send((None, coloring.into_spans())).ok()
            })
        };
        let wid = id.to_string();
        let wait = COLOR_WAIT.saturating_sub(since.elapsed());
        cx.spawn(async move |this, cx| {
            // Dropped with this task, which drops the receiver of a
            // `nu-highlight` request, and the shell then skips it.
            let _coloring = coloring;
            let timer = cx.background_executor().timer(wait);
            let mut next = match future::select(colors.next(), timer).await {
                Either::Left((first, _)) => first,
                Either::Right(((), first)) => {
                    this.update(cx, |this, cx| this.take_colors(&wid, None, cx))
                        .ok()?;
                    first.await
                }
            };
            // No colors at all: no grammar knows the file, or the shell
            // gave none.
            if next.is_none() {
                next = Some((None, Spans::new()));
            }
            while let Some(colored) = next {
                this.update(cx, |this, cx| this.take_colors(&wid, Some(colored), cx))
                    .ok()?;
                next = colors.next().await;
            }
            Some(())
        })
    }

    /// The line a hook asked preview `id` to scroll to, if it hasn't yet:
    /// it shows mid-pane, so the lines to it are colored first too.
    fn unscrolled_line(&self, id: &str) -> usize {
        let Some(Slot {
            control: Control::Preview(control),
            ..
        }) = self.controls.get(id)
        else {
            return 0;
        };
        self.session
            .scroll(id)
            .filter(|(_, request)| *request != control.scrolled)
            .map_or(0, |(line, _)| line)
    }

    /// Show preview `id`'s new text with `colors` that arrived for it, or
    /// as [`PaintedText::recolored`] has it while they are still to come.
    fn take_colors(&mut self, id: &str, colors: Option<Colors>, cx: &mut Context<Self>) {
        let Some(painting) = self.painting.get(id) else {
            return;
        };
        let painted = PaintedText::recolored(self.painted.get(id), painting, colors, cx.theme());
        self.show_painted(id, painted);
        cx.notify();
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

    /// A chart of `id`'s rows, its bars, line or area in `color` or the
    /// theme's first chart color.
    fn render_chart(
        &self,
        id: &str,
        opts: &crate::model::widget::ChartOptions,
        color: Option<gpui::Hsla>,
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
                .when_some(color, |chart, c| chart.fill(move |_, _, _, _| c))
                .into_any_element(),
            ChartKind::Line => LineChart::new(points)
                .id(chart_id)
                .appear(false)
                .x(|p: &Point| p.label.clone())
                .y(|p: &Point| p.value)
                .dot()
                .when_some(color, LineChart::stroke)
                .into_any_element(),
            ChartKind::Area => AreaChart::new(points)
                .id(chart_id)
                .appear(false)
                .x(|p: &Point| p.label.clone())
                .y(|p: &Point| p.value)
                .stroke(color.unwrap_or(theme.chart_1))
                .fill(color.unwrap_or(theme.chart_1).opacity(0.3))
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
            let mut group = h_flex().gap_1();
            let recorder = self.part_recorder(&menu.id);
            for (i, item) in items.iter().enumerate() {
                let button_id = SharedString::from(format!("{}-{i}", menu.id));
                let label = item.name.clone();
                let entry =
                    controls::part(div(), recorder.as_ref(), || format!("menu {}", item.name));
                if item.items.is_empty() {
                    let view = view.clone();
                    let menu_id = menu.id.clone();
                    group = group.child(
                        entry.child(
                            Button::new(button_id)
                                .ghost()
                                .small()
                                .label(label)
                                .on_click(move |_, window, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.dispatch(
                                            Event::Menu(menu_id.clone(), vec![i]),
                                            window,
                                            cx,
                                        )
                                    });
                                }),
                        ),
                    );
                } else {
                    let view = view.clone();
                    let menu_id = menu.id.clone();
                    let entries = item.items.clone();
                    group = group.child(
                        entry.child(
                            Button::new(button_id)
                                .ghost()
                                .small()
                                .label(label)
                                .dropdown_menu(move |popup, window, cx| {
                                    build_menu(
                                        popup,
                                        &entries,
                                        &menu_id,
                                        vec![i],
                                        &view,
                                        window,
                                        cx,
                                    )
                                }),
                        ),
                    );
                }
            }
            bar = bar.child(self.record(div(), &menu.id).child(group));
        }
        Some(bar.into_any_element())
    }

    /// The status bar: `--status` labels, and the settings button at the
    /// right unless it is hidden.
    /// Whether the window draws a status bar along its bottom: there's a
    /// `--status` label or the settings button.
    fn has_status_bar(&self) -> bool {
        self.settings_button
            || self
                .session
                .app
                .iter()
                .into_iter()
                .any(|w| matches!(&w.kind, Kind::Label(o) if o.placement == LabelPlacement::Status))
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let texts: Vec<(String, String)> = self
            .session
            .app
            .iter()
            .into_iter()
            .filter(|w| matches!(&w.kind, Kind::Label(o) if o.placement == LabelPlacement::Status))
            .map(|w| (w.id.clone(), self.session.text(&w.id)))
            .collect();
        if texts.is_empty() && !self.settings_button {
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
                .items_center()
                .children(texts.into_iter().map(|(id, text)| {
                    self.record(div(), &id)
                        .child(style::ansi_text(text, &theme))
                }))
                .when(self.settings_button, |bar| {
                    bar.child(div().flex_1()).child(
                        Button::new("gui-settings")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Settings)
                            .tooltip(format!("Settings ({SETTINGS_KEYS})"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_settings(window, cx)),
                            ),
                    )
                })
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
        self.begin_inspector_frame();
        self.sync_part_recorders(cx);
        self.prepare_inspector();
        let theme = cx.theme().clone();
        let roots: Vec<Widget> = self.session.app.widgets.clone();
        let body = self.render_children(&roots, true, window, cx);
        let menu_bar = self.render_menu_bar(cx);
        let status_bar = self.render_status_bar(cx);
        let overlay = self.inspector_overlay(cx);
        let hook_panel = self.hook_panel(window, cx);
        let panel = self.inspector_panel(window, cx);
        // The GUI, with a hook's panel and then the inspector docked to its
        // right when they are open.
        let gui = v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(menu_bar)
            .child(v_flex().flex_1().min_h_0().p_3().gap_2().children(body))
            .children(status_bar)
            .children(overlay);
        div()
            .id("gui-root")
            .relative()
            .flex()
            .size_full()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, _, _| {
                this.text_pressed = false;
            }))
            .on_key_down(cx.listener(Self::on_key))
            .capture_key_down(cx.listener(Self::hold_key))
            .when(self.inspector.is_some(), |d| {
                d.capture_key_down(cx.listener(Self::inspect_key))
            })
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(self.settings.font_size))
            .child(gui)
            .children(hook_panel)
            .children(panel)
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

/// A tree row for `node` and its children. It starts open when `expanded`
/// says so or a search opened it to show a match (`open`).
fn tree_item(node: &TreeNode, expanded: bool, open: &HashSet<&str>) -> TreeItem {
    TreeItem::new(node.path.clone(), node.label.clone())
        .children(node.children.iter().map(|c| tree_item(c, false, open)))
        .expanded(expanded || open.contains(node.path.as_str()))
}

/// The day a date value names, as the date picker takes it.
fn civil_day(value: &Value) -> Option<jiff::civil::Date> {
    let (year, month, day) = pickers::day_of(value)?;
    jiff::civil::Date::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()
}

fn form_label(w: &Widget) -> Option<String> {
    match &w.kind {
        Kind::TextBox(o) => o.label.clone(),
        Kind::Select(o) | Kind::Radio(o) | Kind::List(o) => o.label.clone(),
        Kind::Slider(o) => o.label.clone(),
        Kind::Number(o) => o.label.clone(),
        Kind::Date(o) => o.label.clone(),
        Kind::Color(o) => o.label.clone(),
        _ => None,
    }
}

/// A disabled `gui color`: its field drawn dimmed, with no focus and no
/// popup. gpui-component's color select has no disabled state, and Tab and
/// Enter would open it.
fn disabled_color(value: Option<Hsla>, theme: &Theme) -> AnyElement {
    let swatch = div()
        .flex_shrink_0()
        .size_4()
        .border_1()
        .border_color(theme.input)
        .rounded(theme.radius / 2.)
        .when_some(value, |d, color| d.bg(color));
    let text = match value {
        Some(color) => div().child(gpui::component::Colorize::to_hex(&color)),
        None => div().text_color(theme.muted_foreground),
    };
    h_flex()
        .w_full()
        .h_8()
        .px_3()
        .gap_2()
        .bg(theme.background)
        .border_1()
        .border_color(theme.input)
        .rounded(theme.radius)
        .text_sm()
        .opacity(0.5)
        .child(swatch)
        .child(text.flex_1())
        .child(gpui::component::Icon::new(IconName::ChevronDown).text_color(theme.muted_foreground))
        .into_any_element()
}

fn muted_text(text: &str, theme: &gpui::component::Theme) -> AnyElement {
    div()
        .text_color(theme.muted_foreground)
        .child(text.to_string())
        .into_any_element()
}

/// Whether `keystroke` is `key` with the platform's command modifier alone:
/// Cmd on macOS, Ctrl elsewhere.
fn platform_chord(keystroke: &Keystroke, key: &str) -> bool {
    let m = &keystroke.modifiers;
    keystroke.key == key
        && !m.shift
        && !m.alt
        && if cfg!(target_os = "macos") {
            m.platform && !m.control
        } else {
            m.control && !m.platform
        }
}

/// What the settings dialog shows for `view`: its theme, font size,
/// `--refresh` and settings button, each changed as it is clicked.
fn settings_panel(view: &Entity<GuiWindow>, cx: &App) -> AnyElement {
    let this = view.read(cx);
    let theme = cx.theme();
    let size = this.settings.font_size;
    let weak = view.downgrade();
    // A switch's flip, run on the window.
    let on = |run: fn(&mut GuiWindow, &mut Window, &mut Context<GuiWindow>)| {
        let weak = weak.clone();
        move |_: &bool, window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| run(this, window, cx));
        }
    };
    let row = |label: SharedString, control: AnyElement| {
        h_flex()
            .w_full()
            .justify_between()
            .gap_4()
            .child(label)
            .child(control)
    };
    let themes = [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System];
    let theme_picker = RadioGroup::horizontal("gui-settings-theme")
        .children(["Light", "Dark", "System"])
        .selected_index(themes.iter().position(|t| *t == this.settings.theme))
        .on_click({
            let weak = weak.clone();
            move |ix: &usize, window, cx| {
                if let Some(choice) = themes.get(*ix).copied() {
                    let _ = weak.update(cx, |this, cx| {
                        this.set_theme(choice, window, cx);
                        this.remember(Pick::Theme(choice), window, cx);
                    });
                }
            }
        });
    let step = |id: &'static str, icon: IconName, by: f32| {
        let next = font_step(size, by);
        Button::new(id)
            .icon(icon)
            .small()
            .disabled(next.is_none())
            .on_click({
                let weak = weak.clone();
                move |_, window, cx| {
                    if let Some(next) = next {
                        let _ = weak.update(cx, |this, cx| {
                            this.set_font_size(next, window, cx);
                            this.remember(Pick::FontSize(next), window, cx);
                        });
                    }
                }
            })
    };
    let font = h_flex()
        .gap_2()
        .items_center()
        .child(step("gui-settings-smaller", IconName::Minus, -1.0))
        .child(
            div()
                .min_w(px(48.))
                .text_center()
                .child(format!("{size} px")),
        )
        .child(step("gui-settings-bigger", IconName::Plus, 1.0));
    let refresh = this.settings.refresh.map(|every| {
        let label = format!("Refresh every {}", duration_text(every));
        let switch = Switch::new("gui-settings-refresh")
            .checked(!this.refresh_paused)
            .on_click(on(|this, window, cx| {
                this.refresh_paused = !this.refresh_paused;
                cx.notify();
                window.refresh();
            }));
        row(label.into(), switch.into_any_element())
    });
    let button = Switch::new("gui-settings-button")
        .checked(this.settings_button)
        .on_click(on(|this, window, cx| {
            this.settings_button = !this.settings_button;
            this.remember(Pick::SettingsButton(this.settings_button), window, cx);
            cx.notify();
            window.refresh();
        }));
    let fonts = this.font_pickers.clone().map(|(text, mono)| {
        // A fixed box at the right of the row, like the other controls.
        let picker = |state: &FontPicker| {
            div()
                .flex_none()
                .w(px(240.))
                .child(Select::new(state))
                .into_any_element()
        };
        [
            row("Font".into(), picker(&text)),
            row("Code font".into(), picker(&mono)),
        ]
    });
    let note = if this.settings.saved.is_some() {
        format!(
            "Saved for new windows too, all but the refresh switch. {SETTINGS_KEYS} opens the \
             settings with the button hidden, and {} opens the inspector.",
            this.inspector_key_text(cx)
        )
    } else {
        format!(
            "These last until the window closes. {SETTINGS_KEYS} opens the settings with the \
             button hidden, and {} opens the inspector.",
            this.inspector_key_text(cx)
        )
    };
    v_flex()
        .gap_4()
        .child(row("Theme".into(), theme_picker.into_any_element()))
        .child(row("Font size".into(), font.into_any_element()))
        .children(fonts.into_iter().flatten())
        .children(refresh)
        .child(row("Settings button".into(), button.into_any_element()))
        .child(
            div()
                .text_size(px(size * 0.85))
                .text_color(theme.muted_foreground)
                .child(note),
        )
        .into_any_element()
}

/// The font size the settings step to from `size`, `by` pixels up or down,
/// kept in [`SETTINGS_FONT_SIZES`]. A size outside it, from the config or
/// `--font-size`, steps back into it.
///
/// # Returns
///
/// The next size, or `None` when the size can't go further that way.
fn font_step(size: f32, by: f32) -> Option<f32> {
    let (min, max) = (*SETTINGS_FONT_SIZES.start(), *SETTINGS_FONT_SIZES.end());
    let next = (size + by).clamp(min, max);
    let onward = if by < 0.0 { next < size } else { next > size };
    onward.then_some(next)
}

/// A `--refresh` interval as the settings show it: `2s`, `500ms`.
fn duration_text(every: Duration) -> String {
    if every.subsec_millis() == 0 {
        format!("{}s", every.as_secs())
    } else {
        format!("{}ms", every.as_millis())
    }
}

/// An empty layer over a table that measures it as it is laid out, and
/// spreads the columns across its width when that changed. The table
/// takes the new widths after the frame, so measuring never waits on
/// itself.
fn fit_columns(state: Entity<TableState<RowsDelegate>>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = f32::from(bounds.size.width);
            if (state.read(cx).delegate().room() - width).abs() < 1.0 {
                return;
            }
            window.defer(cx, move |_, cx| {
                state.update(cx, |table, cx| {
                    if table.delegate_mut().fit_to(width) {
                        table.refresh(cx);
                        cx.notify();
                    }
                });
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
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
        // A key the platform can name is drawn as it names it (`⌘H` on a
        // Mac, `Ctrl+H` elsewhere), at the right like an action's key.
        let os = cx.platform_info().os;
        let shortcut = item
            .key
            .as_deref()
            .and_then(|k| Keystroke::parse_with_os(&normalize_chord(k), os).ok());
        if item.items.is_empty() {
            let view = view.clone();
            let menu_id = menu_id.to_string();
            let name = SharedString::from(item.name.clone());
            let entry = match shortcut {
                Some(stroke) => PopupMenuItem::element(move |_, cx| {
                    h_flex()
                        .w_full()
                        .gap_4()
                        .justify_between()
                        .child(name.clone())
                        .child(
                            Kbd::new(stroke.clone())
                                .p_0()
                                .border_0()
                                .bg(gpui::transparent_white())
                                .text_color(cx.theme().muted_foreground),
                        )
                }),
                None => PopupMenuItem::new(name),
            };
            menu = menu.item(entry.on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.dispatch(Event::Menu(menu_id.clone(), item_path.clone()), window, cx)
                });
            }));
        } else {
            let label = match &shortcut {
                Some(stroke) => format!("{}    {}", item.name, Kbd::format(stroke)),
                None => item.name.clone(),
            };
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

    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use gpui::Keystroke;

    use std::cell::Cell;

    use gpui::component::scroll::Scrollbar;
    use gpui::component::tree::{TreeItem, TreeState};
    use gpui::{AppContext as _, Pixels, ScrollHandle, SharedString, TestAppContext, px};

    use super::{
        ColorRequest, HookCount, PaintKey, PaintedText, Painting, TREE_LEAF, TREE_OPEN,
        TREE_ROW_END, TREE_SHUT, TreeColors, TreeControl, duration_text, font_step, label_width,
        line_ranges, platform_chord, tree_indent,
    };
    use crate::model::paint::{Color, Spans, Style};

    #[test]
    fn the_settings_shortcut_is_the_platforms_command_comma() {
        let key = |text: &'static str| {
            Keystroke::parse(text)
                .map_err(|err| err.to_string())
                .expect("a keystroke")
        };
        let (own, shifted, other) = if cfg!(target_os = "macos") {
            ("cmd-,", "shift-cmd-,", "ctrl-,")
        } else {
            ("ctrl-,", "shift-ctrl-,", "cmd-,")
        };
        assert!(platform_chord(&key(own), ","));
        assert!(!platform_chord(&key(other), ","));
        assert!(!platform_chord(&key(shifted), ","));
        assert!(!platform_chord(&key(own), "w"));
    }

    #[test]
    fn font_sizes_step_within_the_range() {
        assert_eq!(font_step(15.0, 1.0), Some(16.0));
        assert_eq!(font_step(15.0, -1.0), Some(14.0));
        assert_eq!(font_step(32.0, 1.0), None, "the largest");
        assert_eq!(font_step(8.0, -1.0), None, "the smallest");
        // Sizes the config allows outside the range step back into it.
        assert_eq!(font_step(40.0, -1.0), Some(32.0));
        assert_eq!(font_step(40.0, 1.0), None);
        assert_eq!(font_step(6.0, 1.0), Some(8.0));
        assert_eq!(font_step(6.0, -1.0), None);
    }

    #[test]
    fn refresh_intervals_read_as_written() {
        assert_eq!(duration_text(Duration::from_secs(2)), "2s");
        assert_eq!(duration_text(Duration::from_millis(500)), "500ms");
        assert_eq!(duration_text(Duration::from_millis(1500)), "1500ms");
    }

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

    fn key() -> PaintKey {
        PaintKey {
            revision: 1,
            value_revision: 0,
            dark: false,
        }
    }

    #[test]
    fn lines_are_found_without_their_breaks() {
        // As (start, end) pairs: clippy reads `[0..0]` as a mistyped range.
        let ranges = |text: &str| {
            line_ranges(text)
                .iter()
                .map(|line| (line.start, line.end))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ranges("a\nbc\n"),
            [(0, 1), (2, 4)],
            "a last break adds no line"
        );
        assert_eq!(ranges("a\r\n\nb"), [(0, 1), (3, 3), (4, 5)]);
        assert_eq!(ranges(""), [(0, 0)], "empty text is one empty line");
    }

    #[test]
    fn each_line_takes_its_own_part_of_the_colors() {
        let theme = Theme::default();
        let red = Style {
            foreground: Some(Color::Red),
            ..Style::default()
        };
        let mut painted = PaintedText::plain(key(), "ab\ncd\n\nef".into());
        // One run across the first break, one on the last line.
        painted.paint(None, &vec![(1..4, red), (8..9, red)], &theme);
        let runs = |ix: usize| {
            painted
                .line_runs(&painted.lines[ix])
                .map(|(run, _)| (run.start, run.end))
                .collect::<Vec<_>>()
        };
        assert_eq!(painted.line_count(), 4);
        assert_eq!(runs(0), [(1, 2)], "the run's part before the break");
        assert_eq!(runs(1), [(0, 1)], "and its part after");
        assert!(runs(2).is_empty());
        assert_eq!(runs(3), [(1, 2)]);
    }

    #[test]
    fn colors_for_other_text_find_its_lines_again() {
        let theme = Theme::default();
        let mut painted = PaintedText::plain(key(), "a\nb".into());
        assert_eq!(painted.line_count(), 2);
        painted.paint(Some("a\nb\nc".into()), &Vec::new(), &theme);
        assert_eq!(painted.text.as_ref(), "a\nb\nc");
        assert_eq!(painted.line_count(), 3);
        assert!(painted.highlights.is_empty());
    }

    /// The coloring of `text` from `main.rs`, to show under revision 2.
    fn painting(text: &str, dark: bool) -> Painting {
        Painting {
            key: PaintKey {
                revision: 2,
                dark,
                ..key()
            },
            request: ColorRequest {
                text: text.to_string().into(),
                file: "main.rs".into(),
                dark,
            },
            since: Instant::now(),
            _task: gpui::Task::ready(Some(())),
        }
    }

    fn red_first_byte() -> Spans {
        let red = Style {
            foreground: Some(Color::Red),
            ..Style::default()
        };
        vec![(0..1, red)]
    }

    #[test]
    fn new_text_shows_with_the_colors_that_came_for_it() {
        let theme = Theme::default();
        let old = PaintedText::plain(key(), "old".into());
        let new = painting("new\ntext", false);

        let shown =
            PaintedText::recolored(Some(&old), &new, Some((None, red_first_byte())), &theme);

        assert_eq!(shown.text.as_ref(), "new\ntext");
        assert_eq!(shown.line_count(), 2);
        assert_eq!(shown.key, new.key);
        assert_eq!(shown.request.as_ref(), Some(&new.request));
        assert_eq!(shown.highlights.len(), 1);
    }

    #[test]
    fn colors_that_are_slow_leave_new_text_plain_meanwhile() {
        let theme = Theme::default();
        let old = PaintedText::plain(key(), "old".into());
        let new = painting("new", false);

        let shown = PaintedText::recolored(Some(&old), &new, None, &theme);

        assert_eq!(shown.text.as_ref(), "new");
        assert!(shown.highlights.is_empty());
        assert_eq!(
            shown.request.as_ref(),
            Some(&new.request),
            "its colors still to come"
        );
    }

    #[test]
    fn the_same_words_keep_their_old_colors_until_new_ones_come() {
        let theme = Theme::default();
        let light = painting("same", false);
        let colored = PaintedText::recolored(None, &light, Some((None, red_first_byte())), &theme);
        let dark = painting("same", true);

        let kept = PaintedText::recolored(Some(&colored), &dark, None, &theme);
        assert_eq!(
            kept.highlights.len(),
            1,
            "a slow theme change keeps the light colors up"
        );
        assert_eq!(kept.key, dark.key);
        assert_eq!(
            kept.request.as_ref(),
            Some(&dark.request),
            "so a later key change with the same words isn't left waiting"
        );

        let none = PaintedText::recolored(Some(&kept), &dark, Some((None, Spans::new())), &theme);
        assert!(
            none.highlights.is_empty(),
            "no colors at all leaves the words plain"
        );
    }

    #[test]
    fn the_rest_of_the_colors_replace_the_first_lines_ones() {
        let theme = Theme::default();
        let request = painting("a\nb", false);
        let first = PaintedText::recolored(None, &request, Some((None, red_first_byte())), &theme);
        let mut whole = red_first_byte();
        whole.push((2..3, whole[0].1));

        let shown = PaintedText::recolored(Some(&first), &request, Some((None, whole)), &theme);

        assert_eq!(shown.highlights.len(), 2);
        assert!(
            Rc::ptr_eq(&shown.lines, &first.lines),
            "the lines aren't found again"
        );
    }

    #[test]
    fn a_highlighters_own_copy_of_the_text_replaces_it() {
        let theme = Theme::default();
        let request = painting("ls", false);

        let shown = PaintedText::recolored(
            None,
            &request,
            Some((Some("ls\n".into()), red_first_byte())),
            &theme,
        );

        assert_eq!(shown.text.as_ref(), "ls\n");
        assert_eq!(shown.request.as_ref(), Some(&request.request));
    }

    #[test]
    fn the_widest_line_counts_columns_not_bytes() {
        // Four bytes but two columns, then three columns.
        assert_eq!(
            PaintedText::plain(key(), "\u{e9}\u{e9}\nabc".into()).widest,
            1
        );
        // Two wide characters take four columns.
        assert_eq!(
            PaintedText::plain(key(), "\u{4e2d}\u{6587}\nabc".into()).widest,
            0
        );
    }

    /// Whether two widths agree to well under a pixel: the test text system
    /// adds up advances, which can round differently than a product.
    fn same_width(a: Pixels, b: Pixels) -> bool {
        (f32::from(a) - f32::from(b)).abs() < 0.01
    }

    #[gpui::test]
    fn a_label_measures_as_one_line_whatever_its_style(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|window, _| {
            let font = gpui::font("Any");
            let width =
                |label: &str, style| label_width(label.into(), style, &font, px(10.), window);
            let three = width("abc", None);
            assert!(f32::from(three) > 0.);
            assert!(
                same_width(width("a\nc", None), three),
                "a newline measures as a space"
            );
            let bold = Style {
                font_style: lscolors::FontStyle {
                    bold: true,
                    ..lscolors::FontStyle::default()
                },
                ..Style::default()
            };
            assert!(same_width(width("abc", Some((1, bold))), three));
            assert!(
                same_width(width("abc", Some((9, bold))), three),
                "a style starting past the end leaves it plain"
            );
            assert_eq!(width("", Some((0, bold))), Pixels::ZERO);
        });
    }

    #[gpui::test]
    fn tree_rows_are_as_wide_as_the_widest_open_one(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let family = SharedString::from("Any");
            let font = gpui::font(family.clone());
            let width = |label: &str, size| label_width(label.into(), None, &font, size, window);
            let size = px(10.);
            let items = |open| {
                vec![
                    TreeItem::new("a", "short")
                        .expanded(open)
                        .child(TreeItem::new("a.b", "a much longer label")),
                ]
            };
            let state = cx.new(|cx| TreeState::new(cx).items(items(false)));
            let tree = TreeControl {
                state: state.clone(),
                colors: TreeColors::Plain,
                sideways: ScrollHandle::new(),
                width: Cell::new(None),
            };
            let room = |size| {
                [TREE_OPEN, TREE_SHUT, TREE_LEAF]
                    .into_iter()
                    .map(|m| width(m, size))
                    .max()
                    .unwrap_or_default()
                    + px(TREE_ROW_END)
                    + Scrollbar::width()
            };

            let shut = tree.width(&family, size, window, cx);
            assert!(
                same_width(shut, tree_indent(0) + width("short", size) + room(size)),
                "a closed folder's rows don't count"
            );

            state.update(cx, |state, cx| state.set_items(items(true), cx));
            assert_eq!(
                tree.width(&family, size, window, cx),
                shut,
                "kept until the rows are said to change"
            );
            tree.width.set(None);
            let open = tree.width(&family, size, window, cx);
            assert!(same_width(
                open,
                tree_indent(1) + width("a much longer label", size) + room(size)
            ));

            let bigger = px(20.);
            assert!(
                same_width(
                    tree.width(&family, bigger, window, cx),
                    tree_indent(1) + width("a much longer label", bigger) + room(bigger)
                ),
                "a new font size measures again"
            );
        });
    }
}
