use chrono::{FixedOffset, TimeZone as _};
use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_flag, hook_flag, input_flags};
use crate::GuiPlugin;
use crate::model::widget::DateOptions;
use crate::model::{Kind, pickers};

/// `gui date`: a day picked from a calendar.
pub struct GuiDate;

impl PluginCommand for GuiDate {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui date"
    }

    fn description(&self) -> &str {
        "Add a date picker: a field that opens a calendar."
    }

    fn extra_description(&self) -> &str {
        "Its value is a date: local midnight on the day picked, as `'2026-12-03' | into datetime` \
gives, or null before one is picked. A --value shows the day it falls on in its own time zone. \
Hooks set it with a date or 'YYYY-MM-DD' text."
    }

    fn signature(&self) -> Signature {
        let sig = input_flags(builder("gui date"))
            .named(
                "value",
                SyntaxShape::Any,
                "Starting date: a date, or 'YYYY-MM-DD' text.",
                None,
            )
            .named(
                "placeholder",
                SyntaxShape::String,
                "Hint shown while no day is picked.",
                None,
            );
        hook_flag(sig, "on-change", "Hook run when a day is picked.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui form [(gui date --id due --value (date now) --label Due)] | gui run | get values.due",
                description: "Ask for a day, starting from today.",
                result: None,
            },
            Example {
                example: "(gui date --id d --value 2026-12-03T00:00:00+09:00 | gui debug).values.d",
                description: "The value is a date.",
                result: FixedOffset::east_opt(9 * 3600)
                    .and_then(|tokyo| tokyo.with_ymd_and_hms(2026, 12, 3, 0, 0, 0).single())
                    .map(Value::test_date),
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
        let value = match call.get_flag::<Value>("value")? {
            Some(given) => match pickers::date(&given) {
                Some(date) if date.is_nothing() => None,
                Some(date) => Some(date),
                None => {
                    return Err(LabeledError::new("Invalid --value")
                        .with_label(pickers::DATE_HELP, given.span()));
                }
            },
            None => None,
        };
        let opts = DateOptions {
            value,
            placeholder: call.get_flag("placeholder")?,
            label: call.get_flag("label")?,
        };
        let mut build = Build::new(call, input, "date", Kind::Date(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
