use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, color_flag, input_flags};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::Variant;

/// `gui button`: runs a hook when pressed.
pub struct GuiButton;

impl PluginCommand for GuiButton {
    type Plugin = GuiPlugin;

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
        let sig = input_flags(builder("gui button"))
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
            );
        color_flag(sig, "Tint, in place of --variant")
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
            Example {
                example: "gui button Delete --variant danger {|s| if $s.event.kind == confirm { if $s.event.value { rm notes.txt } } else { {action: confirm, title: Delete, message: 'Delete notes.txt?'} } } | gui run",
                description: "Ask before deleting: the hook runs again with the answer.",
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
        build.finish(engine)
    }
}
