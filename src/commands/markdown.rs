use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use std::path::PathBuf;

use nu_protocol::{
    DataSource, Example, LabeledError, PipelineData, ShellError, Signature, Span, Value,
};

use super::{Build, builder, data_flags, text_and_source, text_or_source};
use crate::GuiPlugin;
use crate::model::{Kind, markdown, text};

/// `gui markdown`: rendered Markdown.
pub struct GuiMarkdown;

impl PluginCommand for GuiMarkdown {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui markdown"
    }

    fn description(&self) -> &str {
        "Add a scrollable view of rendered Markdown."
    }

    fn extra_description(&self) -> &str {
        "It shows the --from value, --data or data piped into its own subexpression, else the text \
argument, else the pipeline's data. A closure turns that value into the text, and the argument is \
then ignored. \
Rows from `from md`, which `open` gives for a .md file, show as the Markdown they came from: the \
file's own lines when the rows say which file, else text put back together from the rows, which \
loses emphasis and block quotes."
    }

    fn signature(&self) -> Signature {
        text_or_source(
            data_flags(builder("gui markdown")),
            "text",
            "Markdown source, or a closure that computes it.",
            "Closure that turns the --from value or the data into Markdown.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "open README.md | gui markdown | gui run",
                description: "Read a README.",
                result: None,
            },
            Example {
                example: "open README.md | where element == code | gui markdown | gui run",
                description: "Show only a README's code blocks.",
                result: None,
            },
            Example {
                example: "glob *.md | gui split [(gui table) (gui markdown --from table-0 {|f| open --raw $f })] | gui run",
                description: "Pick a Markdown file and read it beside the list.",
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
        let input = with_file_text(engine, input, call.head)?;
        let (text, source) = text_and_source(call)?;
        let mut build = Build::new(call, input, "markdown", Kind::Markdown { text })?;
        build.widget.source = source;
        build.finish(engine)
    }
}

/// `from md` rows piped from `open`, which names the file they came from,
/// swapped for the lines of the file they cover. Anything else is passed
/// through as it came.
///
/// # Errors
///
/// When the piped stream fails while it is read.
fn with_file_text(
    engine: &EngineInterface,
    input: PipelineData,
    span: Span,
) -> Result<PipelineData, ShellError> {
    let metadata = input.metadata_ref().cloned();
    let Some(DataSource::FilePath(path)) = metadata.as_ref().map(|m| m.data_source.clone()) else {
        return Ok(input);
    };
    let value = match input {
        PipelineData::Value(value, _) => value,
        PipelineData::ListStream(stream, _) => Value::list(stream.into_iter().collect(), span),
        other => return Ok(other),
    };
    let cwd = engine
        .get_current_dir()
        .map(PathBuf::from)
        .unwrap_or_default();
    let text = match &value {
        Value::List { vals, .. } if markdown::is_rows(&value) => {
            std::fs::read_to_string(text::resolve_path(&cwd, &path.to_string_lossy()))
                .ok()
                .and_then(|source| markdown::source_lines(vals, &source))
        }
        _ => None,
    };
    let value = text.map_or(value, |text| Value::string(text, span));
    Ok(PipelineData::Value(value, metadata))
}
