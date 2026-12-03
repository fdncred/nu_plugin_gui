use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, children_shape};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui box`: children inside a titled group box.
pub struct GuiBox;

impl PluginCommand for GuiBox {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui box"
    }

    fn description(&self) -> &str {
        "Group widgets inside a titled, outlined box."
    }

    fn signature(&self) -> Signature {
        builder("gui box")
            .required("title", SyntaxShape::String, "Box title.")
            .required("children", children_shape(), "Widgets inside the box.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui box Options [(gui checkbox 'Hidden files' --id hidden) (gui switch Recursive --id rec)] | gui run",
            description: "A box of options.",
            result: None,
        }]
    }

    fn run(
        &self,
        _plugin: &GuiPlugin,
        engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let kind = Kind::Box {
            title: call.req(0)?,
        };
        Build::container(call, input, "box", 1, kind)?.finish(engine)
    }
}
