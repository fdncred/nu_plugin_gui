use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{
    Build, builder, choice_flags, choice_options, closure_flag, data_flags, hook_flag, input_flags,
};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui select`: a dropdown.
pub struct GuiSelect;

impl PluginCommand for GuiSelect {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui select"
    }

    fn description(&self) -> &str {
        "Add a dropdown with a search box. Its value is the chosen item, or its index with --index."
    }

    fn extra_description(&self) -> &str {
        "`tui select` is a list; its GUI twin is `gui list`. This one is the dropdown GUIs use to pick \
one of many."
    }

    fn signature(&self) -> Signature {
        let sig = choice_flags(input_flags(data_flags(builder("gui select")))).named(
            "placeholder",
            SyntaxShape::String,
            "Text shown before a choice is made.",
            None,
        );
        hook_flag(sig, "on-change", "Hook run when the choice changes.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui select --display name --placeholder 'Pick a file' --id file | gui button Open {|s| {action: submit, selected: $s.values.file} } | gui run | get selected.name",
                description: "Pick a file from a dropdown.",
                result: None,
            },
            Example {
                example: "(gui select [csv json nuon] --index --selected 1 --id fmt | gui debug).values.fmt",
                description: "With --index the value is the position.",
                result: Some(Value::test_int(1)),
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
        opts.placeholder = call.get_flag("placeholder")?;
        let mut build = Build::new(call, input, "select", Kind::Select(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
