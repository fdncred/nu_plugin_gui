use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, children_shape};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui row`: children side by side.
pub struct GuiRow;

impl PluginCommand for GuiRow {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui row"
    }

    fn description(&self) -> &str {
        "Lay widgets out side by side."
    }

    fn extra_description(&self) -> &str {
        "Tables, trees, lists, logs, previews, markdown, images, charts, splits and tabs stretch \
to share the width, and so do a row, column or box holding one. Buttons, labels, forms and other \
controls keep their natural size. --width on a child overrides that."
    }

    fn signature(&self) -> Signature {
        builder("gui row")
            .required(
                "children",
                children_shape(),
                "Widgets built in subexpressions.",
            )
            .named(
                "gap",
                SyntaxShape::Number,
                "Pixels between children (default 8).",
                None,
            )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui row [(gui button OK {|| {action: submit} } --variant primary) (gui button Cancel {|| {action: quit} })] | gui run",
            description: "Two buttons side by side.",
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
        let gap: Option<f64> = call.get_flag("gap")?;
        let kind = Kind::Row {
            gap: gap.map(|g| g as f32),
        };
        Build::container(call, input, "row", 0, kind)?.finish(engine)
    }
}
