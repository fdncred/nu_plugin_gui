use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_flag, color_flag, hook_flag, input_flags};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui switch`: a toggle switch with a label.
pub struct GuiSwitch;

impl PluginCommand for GuiSwitch {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui switch"
    }

    fn description(&self) -> &str {
        "Add a toggle switch. Its value is true or false."
    }

    fn signature(&self) -> Signature {
        hook_flag(
            color_flag(
                input_flags(builder("gui switch"))
                    .required("label", SyntaxShape::String, "Text beside the switch.")
                    .switch("checked", "Start switched on.", Some('c')),
                "Color when on",
            ),
            "on-change",
            "Hook run when the switch is flipped.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui switch 'Dark mode' --id dark --on-change {|s| {action: notify, message: $'dark: ($s.values.dark)'} } | gui run",
            description: "Report each flip in a toast.",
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
        let kind = Kind::Switch {
            label: call.req(0)?,
            checked: call.has_flag("checked")?,
        };
        let mut build = Build::new(call, input, "switch", kind)?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
