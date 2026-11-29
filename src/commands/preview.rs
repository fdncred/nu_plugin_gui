use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, positive, source_arg};
use crate::GpuiPlugin;
use crate::model::Kind;

/// Bytes of a file `gui preview` reads by default.
const DEFAULT_MAX_BYTES: i64 = 64 * 1024;

/// `gui preview`: the file (or value) behind another widget's highlighted row.
pub struct GuiPreview;

impl PluginCommand for GuiPreview {
    type Plugin = GpuiPlugin;

    fn name(&self) -> &str {
        "gui preview"
    }

    fn description(&self) -> &str {
        "Add a text view that follows the highlighted row of a table, tree or list."
    }

    fn extra_description(&self) -> &str {
        "Without --from it follows the first table, tree or list in the window. Without a closure it \
shows the file the row names (a string, or the row's name or path column), a directory listing, or the \
row itself. With a closure it shows what the closure returns for the row."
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
                    "max-bytes",
                    SyntaxShape::Int,
                    "How much of a file to read (default 64 KiB).",
                    None,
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
                example: "$env.config.keybindings | gui split [(gui table --columns [name modifier keycode]) (gui preview {|row| $row.event | to nuon --indent 2 })] | gui run",
                description: "Show each keybinding's event beside the list.",
                result: None,
            },
        ]
    }

    fn run(
        &self,
        _plugin: &GpuiPlugin,
        _engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let max_bytes = positive(
            "--max-bytes",
            call.get_flag("max-bytes")?.unwrap_or(DEFAULT_MAX_BYTES),
            call.head,
        )?;
        let mut build = Build::new(call, input, "preview", Kind::Preview { max_bytes })?;
        build.widget.source = closure_arg(call, 0)?;
        build.finish()
    }
}
