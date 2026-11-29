use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, input_flags};
use crate::GpuiPlugin;
use crate::model::Kind;
use crate::model::widget::Variant;

/// `gui button`: runs a hook when pressed.
pub struct GuiButton;

impl PluginCommand for GuiButton {
    type Plugin = GpuiPlugin;

    fn name(&self) -> &str {
        "gui button"
    }

    fn description(&self) -> &str {
        "Add a button that runs a hook when pressed."
    }

    fn extra_description(&self) -> &str {
        "The hook gets the state record and returns what should happen: nothing, \
{action: submit}, {action: quit}, {action: update, values: {...}}, {action: notify, message: ...}, \
or new data. See `help gui`."
    }

    fn signature(&self) -> Signature {
        input_flags(builder("gui button"))
            .required("label", SyntaxShape::String, "Button text.")
            .optional(
                "hook",
                SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
                "Hook run on each press; receives the state record.",
            )
            .named(
                "variant",
                SyntaxShape::String,
                "Look: default, primary, danger, ghost or outline.",
                None,
            )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui textbox --id name | gui button Save --variant primary {|s| $s.values.name | save -f name.txt; {action: quit} } | gui run",
                description: "Save what was typed, then close the window.",
                result: None,
            },
            Example {
                example: "gui label 0 --id count --size h1 | gui button '+1' {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} } | gui run",
                description: "A counter.",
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
        let variant = match call.get_flag::<String>("variant")? {
            Some(name) => Variant::parse(&name, call.head)?,
            None => Variant::Default,
        };
        let kind = Kind::Button {
            label: call.req(0)?,
            variant,
        };
        let mut build = Build::new(call, input, "button", kind)?;
        build.widget.hooks.on_click = closure_arg(call, 1)?;
        build.finish()
    }
}
