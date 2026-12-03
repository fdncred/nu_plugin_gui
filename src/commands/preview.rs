use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, positive, source_arg};
use crate::GuiPlugin;
use crate::model::Kind;

/// Bytes of a file `gui preview` reads by default.
const DEFAULT_MAX_BYTES: i64 = 64 * 1024;

/// `gui preview`: the file (or value) behind another widget's highlighted row.
pub struct GuiPreview;

impl PluginCommand for GuiPreview {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui preview"
    }

    fn description(&self) -> &str {
        "Add a text view that follows the highlighted row of a table, tree or list."
    }

    fn extra_description(&self) -> &str {
        "Without --from it follows the first table, tree or list in the window. Without a closure it \
shows the file the row names (a string, or the row's name or path column) with its syntax highlighted, \
a directory listing, or the row itself. Nushell files are colored by the shell's nu-highlight, and a \
Markdown file (.md, .markdown) shows rendered. With a closure it shows what the closure returns for \
the row. ANSI colors in the text, as nu-highlight, ansi or bat --color=always write them, are drawn \
as colors."
    }

    fn signature(&self) -> Signature {
        source_arg(
            builder("gui preview")
                .named(
                    "from",
                    SyntaxShape::String,
                    "Id of the table, tree or list to follow.",
                    None,
                )
                .named(
                    "data",
                    SyntaxShape::Any,
                    "Text, or a row naming a file, to show instead of following anything. Hooks can replace it.",
                    None,
                )
                .named(
                    "max-bytes",
                    SyntaxShape::Int,
                    "How much of a file to read (default 64 KiB).",
                    None,
                )
                .switch(
                    "line-numbers",
                    "Number the lines. Long lines then scroll instead of wrapping.",
                    Some('n'),
                ),
            "Closure that turns the highlighted row into text.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run",
                description: "A file browser with a preview pane.",
                result: None,
            },
            Example {
                example: "ls *.rs | gui split [(gui table --columns [name size]) (gui preview --line-numbers)] | gui run",
                description: "Source files with numbered lines.",
                result: None,
            },
            Example {
                example: "$env.config.keybindings | gui split [(gui table --columns [name modifier keycode]) (gui preview {|row| $row.event | to nuon --indent 2 | nu-highlight })] | gui run",
                description: "Show each keybinding's event beside the list, colored as Nushell code.",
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
        let max_bytes = positive(
            "--max-bytes",
            call.get_flag("max-bytes")?.unwrap_or(DEFAULT_MAX_BYTES),
            call.head,
        )?;
        let kind = Kind::Preview {
            max_bytes,
            line_numbers: call.has_flag("line-numbers")?,
        };
        let mut build = Build::new(call, input, "preview", kind)?;
        build.widget.source = closure_arg(call, 0)?;
        build.finish(engine)
    }
}
