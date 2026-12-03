use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, children_shape};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui tab`: one page of a tab bar.
pub struct GuiTab;

impl PluginCommand for GuiTab {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui tab"
    }

    fn description(&self) -> &str {
        "Group widgets as a page of a tab bar. Neighbouring tabs share one bar."
    }

    fn extra_description(&self) -> &str {
        "Each `gui tab` call adds a page; tabs next to each other (at the root, or among a \
container's children) form one bar. A tab's value is true while its page shows, and `page` in the \
state record is the first bar's page index. A hook can switch pages with \
{action: update, values: {<tab id>: true}}."
    }

    fn signature(&self) -> Signature {
        builder("gui tab")
            .required("title", SyntaxShape::String, "Tab title.")
            .required("children", children_shape(), "Widgets on this page.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui tab Files [(ls | gui table)] | gui tab Processes [(ps | gui table)] | gui run",
            description: "Two pages.",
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
        let kind = Kind::Tab {
            title: call.req(0)?,
        };
        Build::container(call, input, "tab", 1, kind)?.finish(engine)
    }
}
