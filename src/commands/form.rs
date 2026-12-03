use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature};

use super::{Build, builder, children_shape};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui form`: inputs as labelled rows.
pub struct GuiForm;

impl PluginCommand for GuiForm {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui form"
    }

    fn description(&self) -> &str {
        "Lay inputs out as labelled form rows, using each child's --label."
    }

    fn signature(&self) -> Signature {
        builder("gui form").required("children", children_shape(), "Inputs, each with --label.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui form [(gui textbox --id name --label Name) (gui textbox --id pass --label Password --password) (gui select [admin user] --id role --label Role)] | gui button 'Sign in' --variant primary {|| {action: submit} } | gui run | get values",
            description: "A sign-in form.",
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
        Build::container(call, input, "form", 0, Kind::Form)?.finish(engine)
    }
}
