//! The `gui` parent command and every `gui *` subcommand, one per file.
//!
//! Builders follow the `tui` shape: each takes nothing, a `gui` value, or
//! data, and returns a `gui` value with one more widget. Containers take
//! their children as a list of `gui` values built in subexpressions.

mod bind;
mod r#box;
mod button;
mod chart;
mod checkbox;
mod color;
mod column;
mod date;
mod debug;
mod form;
mod gui;
mod image;
mod label;
mod list;
mod log;
mod markdown;
mod menu;
mod number;
mod panel;
mod preview;
mod progress;
mod radio;
mod row;
mod run;
mod search;
mod select;
mod separator;
mod slider;
mod split;
mod switch;
mod tab;
mod table;
mod textbox;
mod tree;

pub use bind::GuiBind;
pub use r#box::GuiBox;
pub use button::GuiButton;
pub use chart::GuiChart;
pub use checkbox::GuiCheckbox;
pub use color::GuiColor;
pub use column::GuiColumn;
pub use date::GuiDate;
pub use debug::GuiDebug;
pub use form::GuiForm;
pub use gui::Gui;
pub use image::GuiImage;
pub use label::GuiLabel;
pub use list::GuiList;
pub use log::GuiLog;
pub use markdown::GuiMarkdown;
pub use menu::GuiMenu;
pub use number::GuiNumber;
pub use panel::GuiPanel;
pub use preview::GuiPreview;
pub use progress::GuiProgress;
pub use radio::GuiRadio;
pub use row::GuiRow;
pub use run::GuiRun;
pub use search::GuiSearch;
pub use select::GuiSelect;
pub use separator::GuiSeparator;
pub use slider::GuiSlider;
pub use split::GuiSplit;
pub use switch::GuiSwitch;
pub use tab::GuiTab;
pub use table::GuiTable;
pub use textbox::GuiTextBox;
pub use tree::GuiTree;

use nu_plugin::{EngineInterface, EvaluatedCall};
use nu_protocol::engine::Closure;
use nu_protocol::shell_error::generic::GenericError;
use nu_protocol::{
    Category, LabeledError, ListStream, PipelineData, ShellError, Signature, Span, Spanned,
    SyntaxShape, Type, Value,
};

use crate::model::color::WidgetColor;
use crate::model::size::Size;
use crate::model::widget::ChoiceOptions;
use crate::model::{GuiApp, Kind, Widget, gui_type};

/// Input/output types every builder has: start from nothing, extend a
/// `gui` value, or start from piped data.
pub(crate) fn builder_io_types() -> Vec<(Type, Type)> {
    vec![
        (Type::Nothing, gui_type()),
        (gui_type(), gui_type()),
        (Type::Any, gui_type()),
    ]
}

/// The start of every builder's signature: io types, category, and the
/// flags every widget takes.
pub(crate) fn builder(name: &str) -> Signature {
    Signature::build(name)
        .input_output_types(builder_io_types())
        .category(Category::Viewers)
        .named(
            "id",
            SyntaxShape::String,
            "Widget id. Keys `values` in the result; --from and hooks refer to it.",
            None,
        )
        .switch("focus", "Start with keyboard focus here.", None)
        .named(
            "width",
            SyntaxShape::Any,
            "Width: pixels (200), a percent ('30%') or a share of the free space ('1fr').",
            None,
        )
        .named(
            "height",
            SyntaxShape::Any,
            "Height: pixels (200), a percent ('30%') or a share of the free space ('1fr').",
            None,
        )
}

/// The shape of a container's children argument.
pub(crate) fn children_shape() -> SyntaxShape {
    SyntaxShape::List(Box::new(SyntaxShape::Any))
}

/// `--data` and `--from` for widgets that show data.
pub(crate) fn data_flags(sig: Signature) -> Signature {
    sig.named(
        "data",
        SyntaxShape::Any,
        "Data for this widget alone, instead of the pipeline's.",
        None,
    )
    .named(
        "from",
        SyntaxShape::String,
        "Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one.",
        None,
    )
}

/// `--disabled` and `--label` for inputs.
pub(crate) fn input_flags(sig: Signature) -> Signature {
    sig.switch(
        "disabled",
        "Draw the control greyed out and ignore input.",
        None,
    )
    .named(
        "label",
        SyntaxShape::String,
        "Caption shown in front of the control inside `gui form`.",
        None,
    )
}

/// `--color`, read by every builder that has it.
///
/// # Arguments
///
/// * `what` - what the color is for, which starts the flag's description
pub(crate) fn color_flag(sig: Signature, what: &str) -> Signature {
    sig.named(
        "color",
        SyntaxShape::String,
        format!("{what}: a name (red, green, blue, primary, danger, muted, ...) or '#rrggbb'."),
        None,
    )
}

/// A hook flag: a closure that receives the state record.
pub(crate) fn hook_flag(sig: Signature, name: &str, desc: &str) -> Signature {
    sig.named(
        name,
        SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
        desc,
        None,
    )
}

/// The optional positional source closure.
pub(crate) fn source_arg(sig: Signature, desc: &str) -> Signature {
    sig.optional(
        "source",
        SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
        desc,
    )
}

/// One builder call in progress: the piped `gui` value and the new widget.
///
/// [`Build::new`] reads the input, picks the id and applies the flags every
/// widget takes (`--id`, `--focus`, `--width`, `--height`, and `--data`,
/// `--from`, `--disabled` where the signature has them). The command then
/// sets its own fields on `widget` and calls [`Build::finish`].
pub(crate) struct Build {
    pub app: GuiApp,
    pub widget: Widget,
    /// A stream piped in, kept unread by [`Build::finish`].
    stream: Option<ListStream>,
    span: Span,
}

impl Build {
    pub fn new(
        call: &EvaluatedCall,
        input: PipelineData,
        prefix: &str,
        kind: Kind,
    ) -> Result<Self, ShellError> {
        let span = call.head;
        let (app, stream) = GuiApp::from_input(input, kind.reads_text(), span)?;
        let (id, auto) = app.next_id(prefix, call.get_flag("id")?, span)?;
        let mut widget = Widget::new(id, auto, kind);
        apply_common(call, &mut widget)?;
        Ok(Self {
            app,
            widget,
            stream,
            span,
        })
    }

    /// Like [`Build::new`], for containers: the children positional at
    /// `children_pos` is adopted under the new widget.
    pub fn container(
        call: &EvaluatedCall,
        input: PipelineData,
        prefix: &str,
        children_pos: usize,
        kind: Kind,
    ) -> Result<Self, ShellError> {
        let children = children_arg(call, children_pos)?;
        let mut build = Self::new(call, input, prefix, kind)?;
        let id = build.widget.id.clone();
        build.widget.children = build.app.adopt_children(children, &id, build.span)?;
        Ok(build)
    }

    /// Append the widget and return the extended `gui` value.
    ///
    /// # Errors
    ///
    /// When a piped stream can't be kept (see [`crate::stream::finish`]).
    pub fn finish(mut self, engine: &EngineInterface) -> Result<PipelineData, LabeledError> {
        self.app.push(self.widget);
        Ok(crate::stream::finish(
            engine,
            self.app,
            self.stream,
            self.span,
        )?)
    }
}

fn children_arg(call: &EvaluatedCall, pos: usize) -> Result<Vec<GuiApp>, ShellError> {
    let list: Value = call.req(pos)?;
    let span = list.span();
    let items = match list {
        Value::List { vals, .. } => vals.into_owned(),
        other if GuiApp::from_value(&other).is_some() => vec![other],
        other => {
            return Err(ShellError::Generic(
                GenericError::new(
                    "Expected a list of gui values",
                    format!("got {}", other.get_type()),
                    span,
                )
                .with_help("build each child in parentheses: [(gui table) (gui preview)]"),
            ));
        }
    };
    items.iter().map(GuiApp::expect_value).collect()
}

fn apply_common(call: &EvaluatedCall, widget: &mut Widget) -> Result<(), ShellError> {
    widget.focus = call.has_flag("focus")?;
    if let Some(v) = call.get_flag::<Value>("width")? {
        widget.layout.width = Some(Size::from_value(&v)?);
    }
    if let Some(v) = call.get_flag::<Value>("height")? {
        widget.layout.height = Some(Size::from_value(&v)?);
    }
    // Flags only some signatures have: reading one that isn't there is
    // just `None`.
    if let Some(data) = call.get_flag::<Value>("data")? {
        widget.data = Some(data);
    }
    widget.from = call.get_flag("from")?;
    widget.disabled = call.has_flag("disabled")?;
    if let Some(color) = call.get_flag::<Spanned<String>>("color")? {
        widget.color = Some(WidgetColor::parse(&color.item).ok_or_else(|| {
            ShellError::Generic(GenericError::new(
                "Invalid --color",
                WidgetColor::HELP,
                color.span,
            ))
        })?);
    }
    Ok(())
}

/// A closure flag.
pub(crate) fn closure_flag(
    call: &EvaluatedCall,
    name: &str,
) -> Result<Option<Closure>, ShellError> {
    call.get_flag::<Closure>(name)
}

/// Positionals of widgets that show either fixed text or a closure's
/// output: `gui label hi`, `gui label {|v| ... }`, `gui label hi {|v| ... }`.
pub(crate) fn text_or_source(
    sig: Signature,
    name: &str,
    desc: &str,
    source_desc: &str,
) -> Signature {
    sig.optional(
        name,
        SyntaxShape::OneOf(vec![
            SyntaxShape::String,
            SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
        ]),
        desc,
    )
    .optional(
        "source",
        SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
        source_desc,
    )
}

/// Read the positionals [`text_or_source`] declares.
pub(crate) fn text_and_source(
    call: &EvaluatedCall,
) -> Result<(Option<String>, Option<Closure>), ShellError> {
    match call.opt::<Value>(0)? {
        Some(Value::Closure { val, .. }) => Ok((None, Some(*val))),
        Some(v) => Ok((Some(v.coerce_into_string()?), closure_arg(call, 1)?)),
        None => Ok((None, None)),
    }
}

/// The optional closure positional at `pos`.
pub(crate) fn closure_arg(call: &EvaluatedCall, pos: usize) -> Result<Option<Closure>, ShellError> {
    call.opt::<Closure>(pos)
}

/// Options shared by `gui radio`, `gui select` and `gui list`.
pub(crate) fn choice_flags(sig: Signature) -> Signature {
    sig.optional(
        "items",
        SyntaxShape::List(Box::new(SyntaxShape::Any)),
        "Items to choose from. Without them, the widget's data.",
    )
    .named(
        "display",
        SyntaxShape::String,
        "Record column to show for each item.",
        None,
    )
    .switch("index", "Report item indexes instead of items.", Some('i'))
    .named(
        "selected",
        SyntaxShape::Int,
        "Index of the item selected at start.",
        None,
    )
}

pub(crate) fn choice_options(call: &EvaluatedCall) -> Result<ChoiceOptions, ShellError> {
    let items = match call.opt::<Value>(0)? {
        Some(Value::List { vals, .. }) => Some(vals.into_owned()),
        Some(other) => {
            return Err(ShellError::Generic(GenericError::new(
                "Expected a list of items",
                format!("got {}", other.get_type()),
                other.span(),
            )));
        }
        None => None,
    };
    let selected = match call.get_flag::<i64>("selected")? {
        Some(n) if n < 0 => {
            return Err(ShellError::Generic(GenericError::new(
                "Invalid --selected",
                "the index can't be negative",
                call.head,
            )));
        }
        Some(n) => Some(n as usize),
        None => None,
    };
    Ok(ChoiceOptions {
        items,
        display: call.get_flag("display")?,
        index: call.has_flag("index")?,
        selected,
        placeholder: None,
        horizontal: false,
        multi: false,
        label: call.get_flag("label")?,
    })
}

/// An error for a flag that needs a positive number.
pub(crate) fn positive(flag: &str, n: i64, span: Span) -> Result<usize, ShellError> {
    usize::try_from(n).ok().filter(|n| *n > 0).ok_or_else(|| {
        ShellError::Generic(GenericError::new(
            format!("Invalid {flag}"),
            "it must be greater than zero",
            span,
        ))
    })
}
