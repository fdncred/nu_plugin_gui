use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, data_flags, text_and_source, text_or_source};
use crate::GpuiPlugin;
use crate::model::Kind;
use crate::model::widget::{LabelOptions, LabelPlacement, TextSize};

/// `gui label`: a line of text, the window title, or the status bar.
pub struct GuiLabel;

impl PluginCommand for GuiLabel {
    type Plugin = GpuiPlugin;

    fn name(&self) -> &str {
        "gui label"
    }

    fn description(&self) -> &str {
        "Add text: inline, as the window title (--titlebar), or in the status bar (--status)."
    }

    fn extra_description(&self) -> &str {
        "Without a text argument the label shows its data, or what its closure returns for \
the --from widget's current value. A hook can change it with {action: update, values: {<id>: 'new text'}}."
    }

    fn signature(&self) -> Signature {
        text_or_source(
            data_flags(builder("gui label")),
            "text",
            "The text to show, or a closure that computes it.",
            "Closure that turns the --from value or the data into the text.",
        )
        .switch("titlebar", "Use the text as the window title.", None)
        .switch(
            "status",
            "Show the text in the status bar along the bottom.",
            None,
        )
        .named(
            "size",
            SyntaxShape::String,
            "Text size: small, medium, large, h3, h2 or h1.",
            Some('s'),
        )
        .switch("bold", "Bold text.", Some('b'))
        .switch("muted", "Dimmed text.", Some('m'))
        .named(
            "color",
            SyntaxShape::String,
            "Text color: a name (red, green, blue, ...) or '#rrggbb'.",
            None,
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui label 'Hello from nushell' --size h1 | gui run",
                description: "A window with a heading.",
                result: None,
            },
            Example {
                example: "gui textbox --id name | gui label --from name {|n| $'Hello, ($n)!' } | gui run",
                description: "Greet whatever is typed, as it is typed.",
                result: None,
            },
            Example {
                example: "ls | gui table | gui label --status $'(pwd)' | gui run",
                description: "A table with the current directory in the status bar.",
                result: None,
            },
        ]
    }

    fn run(
        &self,
        _plugin: &GpuiPlugin,
        _engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let size = match call.get_flag::<String>("size")? {
            Some(name) => TextSize::parse(&name, call.head)?,
            None => TextSize::default(),
        };
        let placement = if call.has_flag("titlebar")? {
            LabelPlacement::Titlebar
        } else if call.has_flag("status")? {
            LabelPlacement::Status
        } else {
            LabelPlacement::Inline
        };
        let (text, source) = text_and_source(call)?;
        let opts = LabelOptions {
            text,
            size,
            bold: call.has_flag("bold")?,
            muted: call.has_flag("muted")?,
            color: call.get_flag("color")?,
            placement,
        };
        let mut build = Build::new(call, input, "label", Kind::Label(opts))?;
        build.widget.source = source;
        build.finish()
    }
}
