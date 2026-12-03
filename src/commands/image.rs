use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{Example, LabeledError, PipelineData, Signature};

use super::{Build, builder, data_flags, text_and_source, text_or_source};
use crate::GuiPlugin;
use crate::model::Kind;

/// `gui image`: a picture from a file.
pub struct GuiImage;

impl PluginCommand for GuiImage {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui image"
    }

    fn description(&self) -> &str {
        "Add an image from a file (png, jpeg, gif, webp, svg, bmp, tiff, ico)."
    }

    fn extra_description(&self) -> &str {
        "The path is the --from value (a path, or a record's path or name column), --data or data \
piped into its own subexpression, else the argument. Relative paths are relative to the current \
directory. URLs are not loaded."
    }

    fn signature(&self) -> Signature {
        text_or_source(
            data_flags(builder("gui image")),
            "path",
            "Image file, or a closure that returns its path.",
            "Closure that turns the --from value into a path.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "gui image logo.png --width 320 | gui run",
                description: "Show one image.",
                result: None,
            },
            Example {
                example: "glob *.png | gui split [(gui table) (gui image --from table-0)] | gui run",
                description: "An image browser.",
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
        let (path, source) = text_and_source(call)?;
        let mut build = Build::new(call, input, "image", Kind::Image { path })?;
        build.widget.source = source;
        build.finish(engine)
    }
}
