//! The widget tree a `gui` value carries: one [`Widget`] per builder call.
//!
//! Everything here is plain serde data. A `gui` value is serialized every
//! time it passes between two plugin calls, so nothing in it may depend on
//! process state.

use nu_protocol::engine::Closure;
use nu_protocol::{ShellError, Span, Value};
use serde::{Deserialize, Serialize};

use super::app::StreamId;
use super::color::WidgetColor;
use super::size::Size;

/// One widget and its children.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Widget {
    /// Unique id. Keys `values` in the state record and is the target of `--from`.
    pub id: String,
    /// Whether the id was generated (`table-0`). Generated ids are renumbered
    /// when children built in separate subexpressions collide.
    #[serde(default)]
    pub auto_id: bool,
    pub kind: Kind,
    /// Children of a container (`gui row`, `gui split`, `gui tab`, ...).
    #[serde(default)]
    pub children: Vec<Widget>,
    /// Data for this widget alone: its `--data`, or what was piped into the
    /// subexpression that built it (`gui split [(ls | gui table) ...]`).
    #[serde(default)]
    pub data: Option<Value>,
    /// The columns of `data` its pipeline's metadata marks as paths (`ls`
    /// marks `name`). Empty for `--data`, which has no metadata.
    #[serde(default)]
    path_columns: Vec<String>,
    /// Id of the widget whose current value drives this one.
    #[serde(default)]
    pub from: Option<String>,
    /// Closure that turns this widget's input (the `--from` value, or its
    /// data) into what it shows.
    #[serde(default)]
    pub source: Option<Closure>,
    #[serde(default)]
    pub hooks: Hooks,
    #[serde(default)]
    pub layout: Layout,
    /// Start with keyboard focus here.
    #[serde(default)]
    pub focus: bool,
    #[serde(default)]
    pub disabled: bool,
    /// The `--color` of a label, button, progress bar, switch or chart.
    #[serde(default)]
    pub color: Option<WidgetColor>,
    /// A stream piped into the subexpression that built this widget, kept
    /// unread; its rows arrive in `data` while the window runs.
    #[serde(default)]
    pub stream: Option<StreamId>,
}

impl Widget {
    pub fn new(id: String, auto_id: bool, kind: Kind) -> Self {
        Self {
            id,
            auto_id,
            kind,
            children: Vec::new(),
            data: None,
            path_columns: Vec::new(),
            from: None,
            source: None,
            hooks: Hooks::default(),
            layout: Layout::default(),
            focus: false,
            disabled: false,
            color: None,
            stream: None,
        }
    }

    /// Give the widget data of its own.
    ///
    /// # Arguments
    ///
    /// * `data` - the rows or value the widget shows
    /// * `path_columns` - the columns the data's pipeline metadata marks as
    ///   paths; empty for data without metadata (a hook's, `--data`)
    pub fn set_data(&mut self, data: Value, path_columns: Vec<String>) {
        self.data = Some(data);
        self.path_columns = path_columns;
    }

    /// The columns of the widget's own data that its pipeline metadata
    /// marks as paths.
    pub fn path_columns(&self) -> &[String] {
        &self.path_columns
    }

    /// Whether this widget stretches to fill its parent. Data widgets,
    /// splits and tab bars do; a row, column or box does when something
    /// inside it does; a form and plain controls keep their natural size.
    pub fn fills(&self) -> bool {
        match &self.kind {
            Kind::Row { .. } | Kind::Column { .. } | Kind::Box { .. } => {
                self.children.iter().any(Widget::fills)
            }
            Kind::Form => false,
            kind => kind.fills(),
        }
    }

    /// Visit this widget and every descendant, parents first.
    pub fn for_each<'a>(&'a self, f: &mut impl FnMut(&'a Widget)) {
        f(self);
        for child in &self.children {
            child.for_each(f);
        }
    }

    /// Mutable [`Widget::for_each`].
    pub fn for_each_mut(&mut self, f: &mut impl FnMut(&mut Widget)) {
        f(self);
        for child in &mut self.children {
            child.for_each_mut(f);
        }
    }
}

/// Closures run when the user interacts with a widget. Each receives the
/// state record (see [`crate::model::session::Session::state_record`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Hooks {
    /// `gui button`'s closure.
    #[serde(default)]
    pub on_click: Option<Closure>,
    /// The value of an input changed.
    #[serde(default)]
    pub on_change: Option<Closure>,
    /// Enter in a textbox, or a double-click / Enter on a table, tree or list row.
    #[serde(default)]
    pub on_submit: Option<Closure>,
    /// The highlighted row of a table, tree or list changed.
    #[serde(default)]
    pub on_select: Option<Closure>,
}

/// How a widget sizes itself inside its parent.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub width: Option<Size>,
    #[serde(default)]
    pub height: Option<Size>,
}

/// What a widget is, with the options its builder took.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Kind {
    // Containers.
    /// Children side by side.
    Row {
        gap: Option<f32>,
    },
    /// Children top to bottom.
    Column {
        gap: Option<f32>,
        scroll: bool,
    },
    /// Children in resizable panes.
    Split {
        vertical: bool,
        sizes: Vec<Size>,
    },
    /// One page of a tab bar. Neighbouring `Tab` siblings share one bar.
    Tab {
        title: String,
    },
    /// Children inside a titled group box.
    Box {
        title: String,
    },
    /// Children as labelled form rows, using each child's `--label`.
    Form,

    // Display.
    Label(LabelOptions),
    Markdown {
        text: Option<String>,
    },
    Image {
        path: Option<String>,
    },
    Progress {
        value: Option<f64>,
        total: Option<f64>,
        label: Option<String>,
    },
    Separator {
        vertical: bool,
        label: Option<String>,
    },
    Preview {
        max_bytes: usize,
        /// Number the lines, which then don't wrap.
        #[serde(default)]
        line_numbers: bool,
    },
    Log {
        max_lines: usize,
    },
    Chart(ChartOptions),

    // Input.
    Button {
        label: String,
        variant: Variant,
    },
    TextBox(TextBoxOptions),
    Checkbox {
        label: String,
        checked: bool,
    },
    Switch {
        label: String,
        checked: bool,
    },
    Radio(ChoiceOptions),
    Select(ChoiceOptions),
    Slider(SliderOptions),
    Number(NumberOptions),
    Date(DateOptions),
    Color(ColorOptions),
    Search(SearchOptions),

    // Data.
    Table(TableOptions),
    Tree(TreeOptions),
    List(ChoiceOptions),

    // Window chrome.
    Menu {
        items: Vec<MenuItem>,
    },
}

impl Kind {
    /// Prefix for generated ids (`table-0`) and the `kind` in `gui debug`.
    pub fn type_name(&self) -> &'static str {
        match self {
            Kind::Row { .. } => "row",
            Kind::Column { .. } => "column",
            Kind::Split { .. } => "split",
            Kind::Tab { .. } => "tab",
            Kind::Box { .. } => "box",
            Kind::Form => "form",
            Kind::Label(_) => "label",
            Kind::Markdown { .. } => "markdown",
            Kind::Image { .. } => "image",
            Kind::Progress { .. } => "progress",
            Kind::Separator { .. } => "separator",
            Kind::Preview { .. } => "preview",
            Kind::Log { .. } => "log",
            Kind::Chart(_) => "chart",
            Kind::Button { .. } => "button",
            Kind::TextBox(_) => "textbox",
            Kind::Checkbox { .. } => "checkbox",
            Kind::Switch { .. } => "switch",
            Kind::Radio(_) => "radio",
            Kind::Select(_) => "select",
            Kind::Slider(_) => "slider",
            Kind::Number(_) => "number",
            Kind::Date(_) => "date",
            Kind::Color(_) => "color",
            Kind::Search(_) => "search",
            Kind::Table(_) => "table",
            Kind::Tree(_) => "tree",
            Kind::List(_) => "list",
            Kind::Menu { .. } => "menu",
        }
    }

    /// Builders that show text, which read a byte stream piped into them
    /// whole rather than as lines.
    pub fn reads_text(&self) -> bool {
        matches!(
            self,
            Kind::Label(_) | Kind::Markdown { .. } | Kind::Preview { .. } | Kind::Image { .. }
        )
    }

    pub fn is_container(&self) -> bool {
        matches!(
            self,
            Kind::Row { .. }
                | Kind::Column { .. }
                | Kind::Split { .. }
                | Kind::Tab { .. }
                | Kind::Box { .. }
                | Kind::Form
        )
    }

    /// Widgets with a highlighted row that others can follow with `--from`
    /// and that `selected` in the state record reports.
    pub fn is_selectable(&self) -> bool {
        matches!(
            self,
            Kind::Table(_) | Kind::Tree(_) | Kind::List(_) | Kind::Select(_) | Kind::Radio(_)
        )
    }

    /// Widgets whose rows a `gui search` filters.
    pub fn is_filterable(&self) -> bool {
        matches!(
            self,
            Kind::Table(_) | Kind::Tree(_) | Kind::List(_) | Kind::Log { .. }
        )
    }

    /// Widgets that stretch to fill their parent by default. Controls such
    /// as buttons and textboxes keep their natural size.
    pub fn fills(&self) -> bool {
        matches!(
            self,
            Kind::Row { .. }
                | Kind::Column { .. }
                | Kind::Split { .. }
                | Kind::Tab { .. }
                | Kind::Box { .. }
                | Kind::Form
                | Kind::Markdown { .. }
                | Kind::Image { .. }
                | Kind::Preview { .. }
                | Kind::Log { .. }
                | Kind::Chart(_)
                | Kind::Table(_)
                | Kind::Tree(_)
                | Kind::List(_)
        )
    }

    /// Widgets that show data: their content is resolved from `--data`, the
    /// pipeline, `--from` or a source closure.
    pub fn shows_data(&self) -> bool {
        matches!(
            self,
            Kind::Label(_)
                | Kind::Markdown { .. }
                | Kind::Image { .. }
                | Kind::Progress { .. }
                | Kind::Preview { .. }
                | Kind::Log { .. }
                | Kind::Chart(_)
                | Kind::Table(_)
                | Kind::Tree(_)
                | Kind::List(_)
                | Kind::Radio(_)
                | Kind::Select(_)
        )
    }
}

/// Text style for `gui label`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LabelOptions {
    /// Fixed text. Without it the label shows its resolved content.
    pub text: Option<String>,
    pub size: TextSize,
    pub bold: bool,
    pub muted: bool,
    pub placement: LabelPlacement,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LabelPlacement {
    /// In the layout, where the builder put it.
    #[default]
    Inline,
    /// The window's title bar text.
    Titlebar,
    /// The status bar along the bottom of the window.
    Status,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSize {
    Small,
    #[default]
    Medium,
    Large,
    H3,
    H2,
    H1,
}

impl TextSize {
    pub const NAMES: [&'static str; 6] = ["small", "medium", "large", "h3", "h2", "h1"];

    pub fn parse(name: &str, span: Span) -> Result<Self, ShellError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "small" | "sm" => TextSize::Small,
            "medium" | "md" => TextSize::Medium,
            "large" | "lg" => TextSize::Large,
            "h3" => TextSize::H3,
            "h2" => TextSize::H2,
            "h1" => TextSize::H1,
            _ => return Err(bad_choice("--size", name, &Self::NAMES, span)),
        })
    }

    /// Font size in pixels, before the configured font scale.
    pub fn px(self) -> f32 {
        match self {
            TextSize::Small => 12.0,
            TextSize::Medium => 14.0,
            TextSize::Large => 17.0,
            TextSize::H3 => 20.0,
            TextSize::H2 => 24.0,
            TextSize::H1 => 30.0,
        }
    }
}

/// Button look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Variant {
    #[default]
    Default,
    Primary,
    Danger,
    Ghost,
    Outline,
}

impl Variant {
    pub const NAMES: [&'static str; 5] = ["default", "primary", "danger", "ghost", "outline"];

    pub fn parse(name: &str, span: Span) -> Result<Self, ShellError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "default" => Variant::Default,
            "primary" => Variant::Primary,
            "danger" => Variant::Danger,
            "ghost" => Variant::Ghost,
            "outline" => Variant::Outline,
            _ => return Err(bad_choice("--variant", name, &Self::NAMES, span)),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextBoxOptions {
    pub placeholder: Option<String>,
    pub value: String,
    pub password: bool,
    /// Rows of a multi-line box; `None` is a single line.
    pub rows: Option<usize>,
    /// Shown in front of the box inside `gui form`.
    pub label: Option<String>,
}

/// Items for `gui radio`, `gui select` and `gui list`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChoiceOptions {
    /// Items given as an argument. Without them the items are the widget's
    /// resolved data.
    pub items: Option<Vec<Value>>,
    /// Record column shown for each item.
    pub display: Option<String>,
    /// Report the item's index instead of the item.
    pub index: bool,
    /// Initially selected index.
    pub selected: Option<usize>,
    pub placeholder: Option<String>,
    /// Lay radio buttons out side by side.
    pub horizontal: bool,
    /// Check several items (`gui list`).
    pub multi: bool,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SliderOptions {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
    /// Every bound was an int, so the value is reported as an int.
    pub ints: bool,
    pub label: Option<String>,
}

/// `gui number`: a number typed or stepped with `-` and `+`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumberOptions {
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// How far `-` and `+` move it.
    pub step: f64,
    pub value: Option<f64>,
    /// Every number the flags gave was an int, so the value is reported as
    /// an int and the field takes no decimal point.
    pub ints: bool,
    pub placeholder: Option<String>,
    pub label: Option<String>,
}

/// `gui date`: a day picked from a calendar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DateOptions {
    /// The starting date, a Nushell date.
    pub value: Option<Value>,
    pub placeholder: Option<String>,
    pub label: Option<String>,
}

/// `gui color`: a color picked from a palette or typed as hex.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorOptions {
    /// The starting color, as [`super::pickers::hex`] spells it.
    pub value: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchOptions {
    pub placeholder: Option<String>,
    pub case_sensitive: bool,
    /// Match only these record columns.
    pub columns: Option<Vec<String>>,
    /// Ids of the widgets to filter. Default: every table, tree, list and log.
    pub targets: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TableOptions {
    pub columns: Option<Vec<String>>,
    pub multi: bool,
    pub index: bool,
    pub title: Option<String>,
    /// The columns that hold file paths, drawn in their `LS_COLORS`, when
    /// pipeline metadata can't say (`--paths`).
    #[serde(default)]
    pub paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TreeOptions {
    /// Walk this directory instead of showing nested data.
    pub walk: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartOptions {
    pub kind: ChartKind,
    /// Column for the x axis (bar, line, area) or the slice labels (pie).
    pub x: Option<String>,
    /// Column for the y axis or the slice sizes.
    pub y: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartKind {
    Bar,
    Line,
    Area,
    Pie,
}

impl ChartKind {
    pub const NAMES: [&'static str; 4] = ["bar", "line", "area", "pie"];

    pub fn parse(name: &str, span: Span) -> Result<Self, ShellError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "bar" => ChartKind::Bar,
            "line" => ChartKind::Line,
            "area" => ChartKind::Area,
            "pie" => ChartKind::Pie,
            _ => return Err(bad_choice("--kind", name, &Self::NAMES, span)),
        })
    }
}

/// A menu bar entry, or an item inside one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuItem {
    pub name: String,
    /// Shortcut shown next to the item and bound while the window is open.
    pub key: Option<String>,
    pub action: Option<Closure>,
    pub items: Vec<MenuItem>,
}

/// Error for a flag value outside a fixed list.
pub fn bad_choice(flag: &str, got: &str, names: &[&str], span: Span) -> ShellError {
    ShellError::Generic(nu_protocol::shell_error::generic::GenericError::new(
        format!("Invalid {flag} value"),
        format!("'{got}' is not one of: {}", names.join(", ")),
        span,
    ))
}
