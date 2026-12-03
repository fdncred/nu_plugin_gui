use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, children_shape};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::size::Size;

/// `gui split`: children in panes with draggable dividers.
pub struct GuiSplit;

impl PluginCommand for GuiSplit {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui split"
    }

    fn description(&self) -> &str {
        "Lay widgets out in resizable panes, side by side or stacked (--vertical)."
    }

    fn signature(&self) -> Signature {
        builder("gui split")
            .required("children", children_shape(), "Widgets built in subexpressions.")
            .switch("vertical", "Stack the panes top to bottom.", Some('v'))
            .named(
                "sizes",
                SyntaxShape::List(Box::new(SyntaxShape::Any)),
                "Starting pane sizes: pixels (240), percents ('30%') or shares ('1fr'). Default: equal shares.",
                Some('s'),
            )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui split --sizes ['40%' '1fr'] [(gui table --columns [name size]) (gui preview)] | gui run",
                description: "A file list beside a preview.",
                result: None,
            },
            Example {
                example: "gui split --vertical [(ls | gui table) (ps | gui table)] | gui run",
                description: "Two tables with their own data, one above the other.",
                result: None,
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
        let sizes = match call.get_flag::<Value>("sizes")? {
            Some(v) => Size::list_from_value(&v)?,
            None => Vec::new(),
        };
        let kind = Kind::Split {
            vertical: call.has_flag("vertical")?,
            sizes,
        };
        Build::container(call, input, "split", 0, kind)?.finish(engine)
    }
}
