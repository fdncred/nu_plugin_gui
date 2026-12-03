use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, Spanned, SyntaxShape, Value};

use super::{Build, builder, closure_flag, hook_flag, input_flags};
use crate::GuiPlugin;
use crate::model::widget::ColorOptions;
use crate::model::{Kind, pickers};

/// `gui color`: a color picked from a palette or typed as hex.
pub struct GuiColor;

impl PluginCommand for GuiColor {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui color"
    }

    fn description(&self) -> &str {
        "Add a color picker: a field that opens a palette, sliders and a hex field."
    }

    fn extra_description(&self) -> &str {
        "Its value is the color as lowercase '#rrggbb', or '#rrggbbaa' when it isn't opaque, and \
null before one is picked."
    }

    fn signature(&self) -> Signature {
        let sig = input_flags(builder("gui color")).named(
            "value",
            SyntaxShape::String,
            "Starting color: '#rrggbb', '#rrggbbaa' or '#rgb'.",
            None,
        );
        hook_flag(sig, "on-change", "Hook run when a color is picked.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui form [(gui color --id accent --value '#1e66f5' --label Accent)] | gui run | get values.accent",
                description: "Ask for a color.",
                result: None,
            },
            Example {
                example: "(gui color --id c --value '#ABC' | gui debug).values.c",
                description: "Colors read back as lowercase #rrggbb.",
                result: Some(Value::test_string("#aabbcc")),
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
        let value = match call.get_flag::<Spanned<String>>("value")? {
            Some(given) => Some(pickers::hex(&given.item).ok_or_else(|| {
                LabeledError::new("Invalid --value").with_label(pickers::COLOR_HELP, given.span)
            })?),
            None => None,
        };
        let opts = ColorOptions {
            value,
            label: call.get_flag("label")?,
        };
        let mut build = Build::new(call, input, "color", Kind::Color(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
