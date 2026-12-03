use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_arg, closure_flag, data_flags, hook_flag, source_arg};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::TreeOptions;

/// `gui tree`: nested data or a directory as an expandable tree.
pub struct GuiTree;

impl PluginCommand for GuiTree {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui tree"
    }

    fn description(&self) -> &str {
        "Add an expandable tree of nested data, or of a directory with --walk."
    }

    fn extra_description(&self) -> &str {
        "Records show their keys, lists their indexes. Its value is {path, value} for the \
highlighted node; with --walk, value is the entry's {name, type, size}, its name a full path and \
no size for a folder. --walk reads at most 10000 entries."
    }

    fn signature(&self) -> Signature {
        let sig = source_arg(
            data_flags(builder("gui tree"))
                .named(
                    "walk",
                    SyntaxShape::Directory,
                    "Show this directory's files and folders.",
                    Some('w'),
                )
                .named(
                    "title",
                    SyntaxShape::String,
                    "Caption above the tree.",
                    None,
                ),
            "Closure that turns the --from value or the data into the tree's data.",
        );
        let sig = hook_flag(
            sig,
            "on-select",
            "Hook run when the highlighted node changes.",
        );
        hook_flag(sig, "on-submit", "Hook run on double-click or Enter.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "$env.config | gui tree | gui run",
                description: "Browse the config.",
                result: None,
            },
            Example {
                example: "gui split [(gui tree --walk .) (gui preview)] | gui run",
                description: "Browse a directory with a preview pane.",
                result: None,
            },
            Example {
                example: "({a: {b: 1}} | gui tree --id t | gui debug --events [{select: t, path: a.b}]).values.t.value",
                description: "Highlight a node without a window.",
                result: Some(Value::test_int(1)),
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
        let opts = TreeOptions {
            walk: call.get_flag("walk")?,
            title: call.get_flag("title")?,
        };
        let mut build = Build::new(call, input, "tree", Kind::Tree(opts))?;
        build.widget.source = closure_arg(call, 0)?;
        build.widget.hooks.on_select = closure_flag(call, "on-select")?;
        build.widget.hooks.on_submit = closure_flag(call, "on-submit")?;
        build.finish(engine)
    }
}
