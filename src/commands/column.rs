use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, children_shape};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui column`: children top to bottom.
pub struct GuiColumn;

impl PluginCommand for GuiColumn {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui column"
    }

    fn description(&self) -> &str {
        "Lay widgets out top to bottom."
    }

    fn extra_description(&self) -> &str {
        "The window itself stacks its root widgets this way; use a column to group them inside a \
row, split or tab, or to scroll a long form with --scroll."
    }

    fn signature(&self) -> Signature {
        builder("gui column")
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
            .switch("scroll", "Scroll when the children don't fit.", None)
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui row [(gui column [(gui label Name) (gui textbox --id name)]) (gui column [(gui label Email) (gui textbox --id email)])] | gui run",
            description: "Two labelled fields side by side.",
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
        let kind = Kind::Column {
            gap: gap.map(|g| g as f32),
            scroll: call.has_flag("scroll")?,
        };
        Build::container(call, input, "column", 0, kind)?.finish(engine)
    }
}
