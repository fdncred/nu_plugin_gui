use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Category, Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::builder_io_types;
use crate::GuiPlugin;
use crate::model::{Bind, GuiApp};

/// `gui bind`: a window-wide key chord that runs a hook.
pub struct GuiBind;

impl PluginCommand for GuiBind {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui bind"
    }

    fn description(&self) -> &str {
        "Bind a key chord to a hook while the window is open."
    }

    fn extra_description(&self) -> &str {
        "Chords are modifiers and a key joined by - or +: cmd-s, ctrl+r, alt-shift-x, f5, \
escape. cmd is the Command key on macOS and the Windows/Super key elsewhere. A later bind of the \
same chord wins. Keys a focused text field consumes (plain letters) don't reach a bind."
    }

    fn signature(&self) -> Signature {
        Signature::build("gui bind")
            .category(Category::Viewers)
            .input_output_types(builder_io_types())
            .required(
                "key",
                SyntaxShape::String,
                "The chord, e.g. cmd-s or ctrl+r.",
            )
            .required(
                "hook",
                SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
                "Hook to run; receives the state record.",
            )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui table | gui bind ctrl-r {|| ls } | gui run",
                description: "Reload the table with ctrl-r.",
                result: None,
            },
            Example {
                example: "(gui label hi | gui bind escape {|| {action: quit} } | gui debug --events [{key: esc}]).action",
                description: "Escape closes the window.",
                result: Some(Value::test_string("quit")),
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
        let span = call.head;
        let chord: String = call.req(0)?;
        if chord.trim().is_empty() {
            return Err(LabeledError::new("Empty key chord").with_label("name a key", span));
        }
        let (mut app, stream) = GuiApp::from_input(input, false, span)?;
        app.binds.push(Bind {
            chord,
            closure: call.req(1)?,
        });
        Ok(crate::stream::finish(engine, app, stream, span)?)
    }
}
