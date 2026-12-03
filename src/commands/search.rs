use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_flag, hook_flag};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::SearchOptions;

/// `gui search`: a box that filters tables, trees, lists and logs as you type.
pub struct GuiSearch;

impl PluginCommand for GuiSearch {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui search"
    }

    fn description(&self) -> &str {
        "Add a search box that filters tables, trees, lists and logs as you type."
    }

    fn extra_description(&self) -> &str {
        "A row is kept when any of its cells (or the --columns cells) contains the text. Matching \
ignores case unless --case-sensitive. Without --for it filters every table, tree, list and log."
    }

    fn signature(&self) -> Signature {
        hook_flag(
            builder("gui search")
                .named(
                    "placeholder",
                    SyntaxShape::String,
                    "Hint shown while empty.",
                    None,
                )
                .switch("case-sensitive", "Respect case when matching.", Some('s'))
                .named(
                    "columns",
                    SyntaxShape::List(Box::new(SyntaxShape::String)),
                    "Match only these record columns.",
                    None,
                )
                .named(
                    "for",
                    SyntaxShape::List(Box::new(SyntaxShape::String)),
                    "Ids of the widgets to filter.",
                    None,
                ),
            "on-change",
            "Hook run after each edit.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![Example {
            example: "ls | gui search --placeholder 'filter files' | gui table | gui run",
            description: "A filterable file list.",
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
        let opts = SearchOptions {
            placeholder: call.get_flag("placeholder")?,
            case_sensitive: call.has_flag("case-sensitive")?,
            columns: call.get_flag("columns")?,
            targets: call.get_flag("for")?,
        };
        let mut build = Build::new(call, input, "search", Kind::Search(opts))?;
        build.widget.hooks.on_change = closure_flag(call, "on-change")?;
        build.finish(engine)
    }
}
