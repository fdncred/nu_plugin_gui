use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape, Value};

use super::{Build, builder, closure_arg, closure_flag, data_flags, hook_flag, source_arg};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::TableOptions;

/// `gui table`: rows and columns with a highlighted row.
pub struct GuiTable;

impl PluginCommand for GuiTable {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui table"
    }

    fn description(&self) -> &str {
        "Add a table with sortable columns and a highlighted row."
    }

    fn extra_description(&self) -> &str {
        "Its value is {index, row, position, shown} (plus checked with --multi). Double-click or \
Enter submits the window with the row, its index with --index, or the checked rows with --multi, \
unless --on-submit is given. A lone record is shown as column/value rows."
    }

    fn signature(&self) -> Signature {
        let sig = source_arg(
            data_flags(builder("gui table"))
                .named(
                    "columns",
                    SyntaxShape::List(Box::new(SyntaxShape::String)),
                    "Show only these columns, in this order.",
                    Some('c'),
                )
                .switch("multi", "Show a check box on each row.", Some('m'))
                .switch("index", "Submit row indexes instead of rows.", Some('i'))
                .named(
                    "title",
                    SyntaxShape::String,
                    "Caption above the table.",
                    None,
                )
                .named(
                    "paths",
                    SyntaxShape::List(Box::new(SyntaxShape::String)),
                    "Columns that hold file paths, drawn in their LS_COLORS. Without it, the columns \
pipeline metadata marks (`ls` marks name).",
                    None,
                ),
            "Closure that turns the --from value or the data into rows.",
        );
        let sig = hook_flag(
            sig,
            "on-select",
            "Hook run when the highlighted row changes or a --multi box is ticked.",
        );
        hook_flag(sig, "on-submit", "Hook run on double-click or Enter.")
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui table --columns [name type size] | gui run | get selected.name",
                description: "Pick a file.",
                result: None,
            },
            Example {
                example: "ls | gui split [(gui tree --walk .) (gui table --from tree-0 {|node| ls $node.name })] | gui run",
                description: "A directory tree that lists the highlighted folder.",
                result: None,
            },
            Example {
                example: "1.. | each {|i| sleep 1sec; {tick: $i, at: (date now)} } | gui table | gui run",
                description: "Rows show as a stream produces them.",
                result: None,
            },
            Example {
                example: "[[old new]; [a.txt b.txt]] | gui table --paths [old new] | gui run",
                description: "Color file names that came without pipeline metadata.",
                result: None,
            },
            Example {
                example: "([[name size]; [a 1] [b 2]] | gui table --id t | gui debug --events [{select: t, index: 1}]).values.t.row.name",
                description: "Highlight the second row without a window.",
                result: Some(Value::test_string("b")),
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
        let opts = TableOptions {
            columns: call.get_flag("columns")?,
            multi: call.has_flag("multi")?,
            index: call.has_flag("index")?,
            title: call.get_flag("title")?,
            paths: call.get_flag("paths")?,
        };
        let mut build = Build::new(call, input, "table", Kind::Table(opts))?;
        build.widget.source = closure_arg(call, 0)?;
        build.widget.hooks.on_select = closure_flag(call, "on-select")?;
        build.widget.hooks.on_submit = closure_flag(call, "on-submit")?;
        build.finish(engine)
    }
}
