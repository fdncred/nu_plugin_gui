use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_flag, hook_flag, input_flags};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui checkbox`: an on/off box with a label.
pub struct GuiCheckbox;

impl PluginCommand for GuiCheckbox {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui checkbox"
    }

    fn description(&self) -> &str {
        "Add a checkbox. Its value is true or false."
    }

    fn signature(&self) -> Signature {
        hook_flag(
            input_flags(builder("gui checkbox"))
                .required("label", SyntaxShape::String, "Text beside the box.")
                .switch("checked", "Start checked.", Some('c')),
            "on-change",
            "Hook run when the box is toggled.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui checkbox 'Include hidden files' --id hidden | gui button OK {|| {action: submit} } | gui run | get values.hidden",
                description: "Ask a yes/no question.",
                result: None,
            },
            Example {
                example: "(gui checkbox Hidden --id hidden --checked | gui debug).values.hidden",
                description: "The value of a checked box.",
                result: Some(Value::test_bool(true)),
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
        let kind = Kind::Checkbox {
            label: call.req(0)?,
            checked: call.has_flag("checked")?,
        };
        let mut build = Build::new(call, input, "checkbox", kind)?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
