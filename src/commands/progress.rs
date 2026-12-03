use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, color_flag, data_flags, source_arg};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui progress`: a progress bar.
pub struct GuiProgress;

impl PluginCommand for GuiProgress {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui progress"
    }

    fn description(&self) -> &str {
        "Add a progress bar."
    }

    fn extra_description(&self) -> &str {
        "The bar shows --value out of --total (default 1, so --value is a fraction). A hook moves it \
with {action: update, values: {<id>: 0.5}}, usually from `gui run --refresh`. A closure computes it from \
the --from value."
    }

    fn signature(&self) -> Signature {
        source_arg(
            color_flag(data_flags(builder("gui progress")), "Bar color")
                .named("value", SyntaxShape::Number, "Starting value.", None)
                .named(
                    "total",
                    SyntaxShape::Number,
                    "The value of a full bar.",
                    None,
                )
                .named("label", SyntaxShape::String, "Text beside the bar.", None),
            "Closure that turns the --from value into a number.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui progress --value 0 --total 10 --id p | gui run --refresh 1sec {|s| {action: update, values: {p: (($s.values.p * 10) + 1)}} }",
            description: "A bar that fills over ten seconds.",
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
        let total: Option<f64> = call.get_flag("total")?;
        if let Some(t) = total
            && t <= 0.0
        {
            return Err(LabeledError::new("Invalid --total")
                .with_label("must be greater than zero", call.head));
        }
        let kind = Kind::Progress {
            value: call.get_flag("value")?,
            total,
            label: call.get_flag("label")?,
        };
        let mut build = Build::new(call, input, "progress", kind)?;
        build.widget.source = closure_arg(call, 0)?;
        build.finish(engine)
    }
}
