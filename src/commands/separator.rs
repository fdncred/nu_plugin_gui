use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder};
use crate::GpuiPlugin;
use crate::model::Kind;

/// `gui separator`: a dividing line.
pub struct GuiSeparator;

impl PluginCommand for GuiSeparator {
    type Plugin = GpuiPlugin;

    fn name(&self) -> &str {
        "gui separator"
    }

    fn description(&self) -> &str {
        "Add a dividing line, optionally with a caption in it."
    }

    fn signature(&self) -> Signature {
        builder("gui separator")
            .optional("label", SyntaxShape::String, "Caption in the line.")
            .switch(
                "vertical",
                "Draw a vertical line, for use in `gui row`.",
                Some('v'),
            )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui label Top | gui separator Details | gui label Bottom | gui run",
            description: "A captioned rule between two labels.",
            result: None,
        }]
    }

    fn run(
        &self,
        _plugin: &GpuiPlugin,
        _engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let kind = Kind::Separator {
            vertical: call.has_flag("vertical")?,
            label: call.opt(0)?,
        };
        Build::new(call, input, "separator", kind)?.finish()
    }
}
