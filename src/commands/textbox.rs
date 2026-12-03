use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_flag, hook_flag, input_flags, positive};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::TextBoxOptions;

/// `gui textbox`: a text field.
pub struct GuiTextBox;

impl PluginCommand for GuiTextBox {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui textbox"
    }

    fn description(&self) -> &str {
        "Add a text field, single-line or multi-line (--rows)."
    }

    fn extra_description(&self) -> &str {
        "Its value is the text. Enter in a single-line box runs --on-submit; without that hook it \
submits the window, so `gui textbox | gui run | get selected` is a prompt."
    }

    fn signature(&self) -> Signature {
        let sig = input_flags(builder("gui textbox"))
            .named(
                "placeholder",
                SyntaxShape::String,
                "Hint shown while empty.",
                None,
            )
            .named("value", SyntaxShape::String, "Initial text.", None)
            .switch("password", "Hide the text as it is typed.", None)
            .named(
                "rows",
                SyntaxShape::Int,
                "Make a multi-line box this many rows tall.",
                None,
            );
        let sig = hook_flag(sig, "on-change", "Hook run after each edit.");
        hook_flag(
            sig,
            "on-submit",
            "Hook run when Enter is pressed (single-line only).",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui textbox --placeholder 'Your name' | gui run | get selected",
                description: "Ask for a line of text.",
                result: None,
            },
            Example {
                example: "(gui textbox --id name --value nu | gui debug).values.name",
                description: "The textbox's value is its text.",
                result: Some(Value::test_string("nu")),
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
        let rows = match call.get_flag::<i64>("rows")? {
            Some(n) => Some(positive("--rows", n, call.head)?),
            None => None,
        };
        let opts = TextBoxOptions {
            placeholder: call.get_flag("placeholder")?,
            value: call.get_flag("value")?.unwrap_or_default(),
            password: call.has_flag("password")?,
            rows,
            label: call.get_flag("label")?,
        };
        let mut build = Build::new(call, input, "textbox", Kind::TextBox(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.widget.hooks.on_submit = closure_flag(call, "on-submit")?;
        build.finish(engine)
    }
}
