use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, Value};

use super::{
    Build, builder, choice_flags, choice_options, closure_arg, closure_flag, data_flags, hook_flag,
    source_arg,
};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui list`: a scrolling list to pick one or several items from.
pub struct GuiList;

impl PluginCommand for GuiList {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui list"
    }

    fn description(&self) -> &str {
        "Add a scrolling list of items to pick from; check several with --multi."
    }

    fn extra_description(&self) -> &str {
        "This is `tui select`'s GUI twin. Double-click or Enter submits the window with the item \
(or the checked items with --multi), unless --on-submit is given."
    }

    fn signature(&self) -> Signature {
        let sig = source_arg(
            choice_flags(data_flags(builder("gui list"))).switch(
                "multi",
                "Show a check box on each item.",
                Some('m'),
            ),
            "Closure that turns the --from value or the data into items.",
        );
        let sig = hook_flag(
            sig,
            "on-select",
            "Hook run when the highlighted item changes or a --multi box is ticked.",
        );
        hook_flag(sig, "on-submit", "Hook run on double-click or Enter.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui list [apple banana cherry] | gui run | get selected",
                description: "Pick a fruit.",
                result: None,
            },
            Example {
                example: "(gui list [apple banana cherry] --id fruit --selected 1 | gui debug).values.fruit.row",
                description: "The list's value holds the highlighted item.",
                result: Some(Value::test_string("banana")),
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
        opts.multi = call.has_flag("multi")?;
        let mut build = Build::new(call, input, "list", Kind::List(opts))?;
        build.widget.source = closure_arg(call, 1)?;
        build.widget.hooks.on_select = closure_flag(call, "on-select")?;
        build.widget.hooks.on_submit = closure_flag(call, "on-submit")?;
        build.finish(engine)
    }
}
