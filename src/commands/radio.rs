use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, Value};

use super::{
    Build, builder, choice_flags, choice_options, closure_flag, data_flags, hook_flag, input_flags,
};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui radio`: one choice out of a few, all visible.
pub struct GuiRadio;

impl PluginCommand for GuiRadio {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui radio"
    }

    fn description(&self) -> &str {
        "Add a group of radio buttons. Its value is the chosen item, or its index with --index."
    }

    fn signature(&self) -> Signature {
        let sig = choice_flags(input_flags(data_flags(builder("gui radio")))).switch(
            "horizontal",
            "Lay the buttons out side by side.",
            None,
        );
        hook_flag(sig, "on-change", "Hook run when the choice changes.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui radio [small medium large] --id size --selected 1 | gui button OK {|| {action: submit} } | gui run | get values.size",
                description: "Pick a size.",
                result: None,
            },
            Example {
                example: "(gui radio [small medium large] --id size --selected 2 | gui debug).values.size",
                description: "The value is the selected item.",
                result: Some(Value::test_string("large")),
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
        let mut opts = choice_options(call)?;
        opts.horizontal = call.has_flag("horizontal")?;
        let mut build = Build::new(call, input, "radio", Kind::Radio(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
