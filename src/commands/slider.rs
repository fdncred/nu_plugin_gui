use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_flag, hook_flag, input_flags};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::SliderOptions;

/// `gui slider`: pick a number by dragging.
pub struct GuiSlider;

impl PluginCommand for GuiSlider {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui slider"
    }

    fn description(&self) -> &str {
        "Add a slider. Its value is a number: an int when --min, --max, --step and --value are \
all ints."
    }

    fn signature(&self) -> Signature {
        hook_flag(
            input_flags(builder("gui slider"))
                .named(
                    "min",
                    SyntaxShape::Number,
                    "Lowest value (default 0).",
                    None,
                )
                .named(
                    "max",
                    SyntaxShape::Number,
                    "Highest value (default 100).",
                    None,
                )
                .named(
                    "step",
                    SyntaxShape::Number,
                    "Step between values (default 1).",
                    None,
                )
                .named(
                    "value",
                    SyntaxShape::Number,
                    "Starting value (default --min).",
                    None,
                ),
            "on-change",
            "Hook run when the slider is released at a new value.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui slider --id size --min 8 --max 32 --value 14 | gui label --from size {|n| $'($n)px' } | gui run",
                description: "Show the slider's value as it moves.",
                result: None,
            },
            Example {
                example: "(gui slider --id volume --max 10 --value 7 | gui debug).values.volume",
                description: "An int slider's value.",
                result: Some(Value::test_int(7)),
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
        let number = |name: &str, default: f64| -> Result<(f64, bool), LabeledError> {
            Ok(match call.get_flag::<Value>(name)? {
                Some(Value::Int { val, .. }) => (val as f64, true),
                Some(v) => (v.as_float()?, false),
                None => (default, true),
            })
        };
        let (min, min_int) = number("min", 0.0)?;
        let (max, max_int) = number("max", 100.0)?;
        let (step, step_int) = number("step", 1.0)?;
        let (value, value_int) = number("value", min)?;
        if min.is_nan() || max.is_nan() || min >= max {
            return Err(LabeledError::new("Invalid slider range")
                .with_label("--min must be less than --max", call.head));
        }
        if step <= 0.0 {
            return Err(LabeledError::new("Invalid --step")
                .with_label("must be greater than zero", call.head));
        }
        let opts = SliderOptions {
            min,
            max,
            step,
            value: value.clamp(min, max),
            ints: min_int && max_int && step_int && value_int,
            label: call.get_flag("label")?,
        };
        let mut build = Build::new(call, input, "slider", Kind::Slider(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
