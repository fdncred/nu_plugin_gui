use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Category, Example, LabeledError, PipelineData, Signature, Type, Value};

use crate::GuiPlugin;

/// `gui`: the family's help page.
pub struct Gui;

impl PluginCommand for Gui {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui"
    }

    fn description(&self) -> &str {
        "Build desktop GUIs from composable commands, drawn with GPUI."
    }

    fn extra_description(&self) -> &str {
        r#"Builders add widgets to a `gui` value; `gui run` opens the window and returns a record when it closes:

    ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run

Builders take nothing, a gui value, or data. Containers (row, column, split, tab, box, form) take their
children as a list of gui values built in subexpressions. Widgets get ids like table-0 unless --id is
given. A widget shows, in order of preference: what its closure returns for its --from widget's
current value, its --data or data piped into its subexpression, data piped into a container it's
in, then the pipeline's data.

Every hook gets the state record {action, event, focused, selected, values, ...} as $in and returns:
  nothing                                   no change
  {action: submit, selected?: any}          close the window; gui run returns that selection
  {action: quit}                            close the window
  {action: update, values?: {id: v}, data?, title?}   set widget values, replace data, retitle
  {action: notify, message: str, level?: info|success|warning|error}   show a toast
  {action: confirm, message: str, title?}   ask OK or Cancel, then run the hook again
  anything else                             replaces the pipeline data, so tables showing it redraw

An update can also select, scroll, focus, open a dialog or panel, and keep vars for later hooks.

`gui debug` runs the same GUI without a window and replays --events, for tests and scripts. The docs
folder of the repository has a page for every command."#
    }

    fn signature(&self) -> Signature {
        Signature::build("gui")
            .category(Category::Viewers)
            .input_output_types(vec![(Type::Nothing, Type::String)])
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "gui",
            description: "Show this help and the list of gui commands.",
            result: None,
        }]
    }

    fn run(
        &self,
        _plugin: &GuiPlugin,
        engine: &EngineInterface,
        call: &EvaluatedCall,
        _input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        Ok(PipelineData::value(
            Value::string(engine.get_help()?, call.head),
            None,
        ))
    }
}
