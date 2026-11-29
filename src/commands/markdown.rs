use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature};

use super::{Build, builder, data_flags, text_and_source, text_or_source};
use crate::GpuiPlugin;
use crate::model::Kind;

/// `gui markdown`: rendered Markdown.
pub struct GuiMarkdown;

impl PluginCommand for GuiMarkdown {
    type Plugin = GpuiPlugin;

    fn name(&self) -> &str {
        "gui markdown"
    }

    fn description(&self) -> &str {
        "Add a scrollable view of rendered Markdown."
    }

    fn extra_description(&self) -> &str {
        "The text is the argument, else what the closure returns for the --from value, else the data."
    }

    fn signature(&self) -> Signature {
        text_or_source(
            data_flags(builder("gui markdown")),
            "text",
            "Markdown source, or a closure that computes it.",
            "Closure that turns the --from value or the data into Markdown.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "open --raw README.md | gui markdown | gui run",
                description: "Read a README.",
                result: None,
            },
            Example {
                example: "glob *.md | gui split [(gui table) (gui markdown --from table-0 {|f| open --raw $f })] | gui run",
                description: "Pick a Markdown file and read it beside the list.",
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
        let (text, source) = text_and_source(call)?;
        let mut build = Build::new(call, input, "markdown", Kind::Markdown { text })?;
        build.widget.source = source;
        build.finish()
    }
}
