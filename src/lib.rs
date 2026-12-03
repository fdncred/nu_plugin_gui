//! `nu_plugin_gui`: composable `gui *` commands that build a desktop GUI,
//! drawn with GPUI.
//!
//! - [`commands`]: one Nushell command per file. Builders append widgets to
//!   a `gui` custom value; `gui run` opens a window; `gui debug` runs the
//!   same GUI without one.
//! - [`model`]: the widget tree and the per-window state machine, with no
//!   GPUI types, so it is unit-tested and shared by `gui run` and `gui debug`.
//! - [`runtime`]: the channel between a `gui run` call thread and the GPUI
//!   main thread.
//! - [`term`]: `gui run --term`, which draws the GUI in the terminal with
//!   kitty graphics or sixel and reads the terminal's mouse and keys.
//! - [`ui`]: the GPUI view that draws a session and turns clicks and
//!   keystrokes into session events.

// Every command returns nushell's `ShellError`, which is large; nushell's own
// plugins allow this lint for the same reason.
#![allow(clippy::result_large_err)]

pub mod commands;
pub mod model;
pub mod runtime;
pub mod stream;
pub mod term;
pub mod ui;

use nu_plugin::{EngineInterface, Plugin, PluginCommand};
use nu_protocol::{CustomValue, LabeledError};

/// The plugin: every `gui` command.
pub struct GuiPlugin;

impl Plugin for GuiPlugin {
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }

    fn commands(&self) -> Vec<Box<dyn PluginCommand<Plugin = Self>>> {
        use commands::*;
        vec![
            Box::new(Gui),
            Box::new(GuiRun),
            Box::new(GuiDebug),
            Box::new(GuiBind),
            Box::new(GuiMenu),
            Box::new(GuiPanel),
            // Layout
            Box::new(GuiRow),
            Box::new(GuiColumn),
            Box::new(GuiSplit),
            Box::new(GuiTab),
            Box::new(GuiBox),
            Box::new(GuiForm),
            // Display
            Box::new(GuiLabel),
            Box::new(GuiMarkdown),
            Box::new(GuiImage),
            Box::new(GuiProgress),
            Box::new(GuiSeparator),
            Box::new(GuiPreview),
            Box::new(GuiLog),
            Box::new(GuiChart),
            // Input
            Box::new(GuiButton),
            Box::new(GuiTextBox),
            Box::new(GuiCheckbox),
            Box::new(GuiSwitch),
            Box::new(GuiRadio),
            Box::new(GuiSelect),
            Box::new(GuiSlider),
            Box::new(GuiNumber),
            Box::new(GuiDate),
            Box::new(GuiColor),
            Box::new(GuiSearch),
            // Data
            Box::new(GuiTable),
            Box::new(GuiTree),
            Box::new(GuiList),
        ]
    }

    /// A `gui` value that named kept streams was dropped (see [`stream`]).
    fn custom_value_dropped(
        &self,
        engine: &EngineInterface,
        custom_value: Box<dyn CustomValue>,
    ) -> Result<(), LabeledError> {
        if let Some(app) = custom_value.as_any().downcast_ref::<model::GuiApp>() {
            stream::dropped(engine, app)?;
        }
        Ok(())
    }
}
