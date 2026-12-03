use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, color_flag, data_flags, source_arg};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::{ChartKind, ChartOptions};

/// `gui chart`: a bar, line, area or pie chart of the data.
pub struct GuiChart;

impl PluginCommand for GuiChart {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui chart"
    }

    fn description(&self) -> &str {
        "Add a bar, line, area or pie chart of a table's columns."
    }

    fn extra_description(&self) -> &str {
        "Each row is one point (or slice). --x names the label column and --y the number column; \
without them the first column is x and the first numeric column is y. Filesizes and durations \
are charted as their raw numbers (bytes, nanoseconds)."
    }

    fn signature(&self) -> Signature {
        source_arg(
            color_flag(
                data_flags(builder("gui chart")),
                "Color of the bars, line or area (pie slices keep the theme's)",
            )
            .named(
                "kind",
                SyntaxShape::String,
                "bar (default), line, area or pie.",
                Some('k'),
            )
            .named("x", SyntaxShape::String, "Label column.", Some('x'))
            .named("y", SyntaxShape::String, "Number column.", Some('y'))
            .named(
                "title",
                SyntaxShape::String,
                "Caption above the chart.",
                None,
            ),
            "Closure that turns the --from value or the data into rows.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | where type == file | gui chart --x name --y size | gui run",
                description: "File sizes as bars.",
                result: None,
            },
            Example {
                example: "ps | sort-by mem -r | first 8 | gui chart --kind pie --x name --y mem | gui run",
                description: "The biggest processes' memory as a pie.",
                result: None,
            },
        ]
    }

    fn run(
        &self,
        _plugin: &GuiPlugin,
        engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let kind = match call.get_flag::<String>("kind")? {
            Some(name) => ChartKind::parse(&name, call.head)?,
            None => ChartKind::Bar,
        };
        let opts = ChartOptions {
            kind,
            x: call.get_flag("x")?,
            y: call.get_flag("y")?,
            title: call.get_flag("title")?,
        };
        let mut build = Build::new(call, input, "chart", Kind::Chart(opts))?;
        build.widget.source = closure_arg(call, 0)?;
        build.finish(engine)
    }
}
