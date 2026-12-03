use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_flag, hook_flag, input_flags};
use crate::GuiPlugin;
use crate::model::widget::NumberOptions;
use crate::model::{Kind, pickers};

/// `gui number`: a number typed or stepped.
pub struct GuiNumber;

impl PluginCommand for GuiNumber {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui number"
    }

    fn description(&self) -> &str {
        "Add a number field with - and + buttons."
    }

    fn extra_description(&self) -> &str {
        "Its value is an int when every number given to it is an int, else a float, and null \
while the field is empty. It takes only a number's characters; the buttons and the up and down \
keys step by --step. A number past --min or --max counts as that bound, and the field shows the \
bound once it loses focus. Enter runs --on-submit; without that hook it submits the window, as a \
textbox does."
    }

    fn signature(&self) -> Signature {
        let sig = input_flags(builder("gui number"))
            .named("min", SyntaxShape::Number, "Lowest value.", None)
            .named("max", SyntaxShape::Number, "Highest value.", None)
            .named(
                "step",
                SyntaxShape::Number,
                "How far - and + move it (default 1).",
                None,
            )
            .named("value", SyntaxShape::Number, "Starting value.", None)
            .named(
                "placeholder",
                SyntaxShape::String,
                "Hint shown while empty.",
                None,
            );
        let sig = hook_flag(sig, "on-change", "Hook run after each edit or step.");
        hook_flag(sig, "on-submit", "Hook run when Enter is pressed.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui form [(gui number --id copies --min 1 --max 99 --value 1 --label Copies)] | gui run | get values.copies",
                description: "Ask how many.",
                result: None,
            },
            Example {
                example: "(gui number --id n --max 10 | gui debug --events [{change: n, value: 25}]).values.n",
                description: "A number past --max counts as --max.",
                result: Some(Value::test_int(10)),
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
        let mut ints = true;
        let mut number = |name: &str| -> Result<Option<f64>, LabeledError> {
            Ok(match call.get_flag::<Value>(name)? {
                Some(Value::Int { val, .. }) => Some(val as f64),
                Some(v) => {
                    ints = false;
                    Some(v.as_float()?)
                }
                None => None,
            })
        };
        let min = number("min")?;
        let max = number("max")?;
        let step = number("step")?.unwrap_or(1.0);
        let value = number("value")?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(LabeledError::new("Invalid number range")
                .with_label("--min must not be more than --max", call.head));
        }
        if step <= 0.0 || !step.is_finite() {
            return Err(LabeledError::new("Invalid --step")
                .with_label("must be greater than zero", call.head));
        }
        let opts = NumberOptions {
            min,
            max,
            step,
            value: value.map(|n| pickers::clamp(n, min, max)),
            ints,
            placeholder: call.get_flag("placeholder")?,
            label: call.get_flag("label")?,
        };
        let mut build = Build::new(call, input, "number", Kind::Number(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.widget.hooks.on_submit = closure_flag(call, "on-submit")?;
        build.finish(engine)
    }
}
