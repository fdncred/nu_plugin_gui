use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Category, Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::builder_io_types;
use crate::GuiPlugin;
use crate::model::GuiApp;
use crate::model::hooks::MarkdownPage;

/// `gui panel`: Markdown docked on the right when the window opens.
pub struct GuiPanel;

impl PluginCommand for GuiPanel {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui panel"
    }

    fn description(&self) -> &str {
        "Dock Markdown on the right of the window when it opens."
    }

    fn extra_description(&self) -> &str {
        "It is the panel a hook's panel field sets: hooks see it as panel in the state record, \
replace it with {action: update, panel: {title?, markdown}} and close it with panel: null, and \
its close button closes it too. A later gui panel wins."
    }

    fn signature(&self) -> Signature {
        Signature::build("gui panel")
            .category(Category::Viewers)
            .input_output_types(builder_io_types())
            .required("markdown", SyntaxShape::String, "Markdown to show.")
            .named(
                "title",
                SyntaxShape::String,
                "Title along the top of the panel.",
                None,
            )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui label hi | gui panel '**h** shows help' --title Keys | gui run",
                description: "Open a window with a panel of help on the right.",
                result: None,
            },
            Example {
                example: "(gui label hi | gui panel '**h** shows help' --title Keys | gui debug).panel.title",
                description: "Hooks see the panel in the state record.",
                result: Some(Value::test_string("Keys")),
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
        let (mut app, stream) = GuiApp::from_input(input, false, span)?;
        app.panel = Some(MarkdownPage {
            title: call.get_flag("title")?,
            markdown: call.req(0)?,
        });
        Ok(crate::stream::finish(engine, app, stream, span)?)
    }
}
