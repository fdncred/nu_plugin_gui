use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature, SyntaxShape};

use super::{Build, builder, closure_arg, data_flags, positive, source_arg};
use crate::GuiPlugin;
use crate::model::Kind;

const DEFAULT_MAX_LINES: i64 = 10_000;

/// `gui log`: lines of text, newest at the bottom.
pub struct GuiLog;

impl PluginCommand for GuiLog {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui log"
    }

    fn description(&self) -> &str {
        "Add a scrolling log view: one line per item, newest at the bottom."
    }

    fn extra_description(&self) -> &str {
        "Piped input is collected when the builder runs, because a plugin can't hold a stream between \
two commands. To keep a log growing, return new lines from `gui run --refresh`, or set them with \
{action: update, values: {<id>: [...lines]}}."
    }

    fn signature(&self) -> Signature {
        source_arg(
            data_flags(builder("gui log")).named(
                "max-lines",
                SyntaxShape::Int,
                "Keep only the newest lines (default 10000).",
                None,
            ),
            "Closure that turns the --from value or the data into lines.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "^tail -f app.log | gui log | gui run",
                description: "Follow a file: each line shows as tail prints it.",
                result: None,
            },
            Example {
                example: "gui log --id log | gui run --refresh 1sec {|s| {action: update, values: {log: ($s.values.log? | default [] | append (date now | format date '%T'))}} }",
                description: "A clock that logs a line a second.",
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
        let max_lines = positive(
            "--max-lines",
            call.get_flag("max-lines")?.unwrap_or(DEFAULT_MAX_LINES),
            call.head,
        )?;
        let mut build = Build::new(call, input, "log", Kind::Log { max_lines })?;
        build.widget.source = closure_arg(call, 0)?;
        build.finish(engine)
    }
}
