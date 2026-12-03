//! Runs every command example that has an expected result. They all use
//! `gui debug`, which drives the GUI without a window, so this needs no
//! display. Examples that open a window have no result and are skipped.

#![allow(clippy::result_large_err)]

use nu_plugin_gui::GuiPlugin;
use nu_plugin_gui::commands::*;
use nu_plugin_test_support::PluginTest;
use nu_protocol::ShellError;

#[test]
fn command_examples() -> Result<(), ShellError> {
    let mut t = PluginTest::new("gui", GuiPlugin.into())?;
    t.test_command_examples(&Gui)?;
    t.test_command_examples(&GuiRun)?;
    t.test_command_examples(&GuiDebug)?;
    t.test_command_examples(&GuiBind)?;
    t.test_command_examples(&GuiMenu)?;
    t.test_command_examples(&GuiRow)?;
    t.test_command_examples(&GuiColumn)?;
    t.test_command_examples(&GuiSplit)?;
    t.test_command_examples(&GuiTab)?;
    t.test_command_examples(&GuiBox)?;
    t.test_command_examples(&GuiForm)?;
    t.test_command_examples(&GuiLabel)?;
    t.test_command_examples(&GuiMarkdown)?;
    t.test_command_examples(&GuiImage)?;
    t.test_command_examples(&GuiProgress)?;
    t.test_command_examples(&GuiSeparator)?;
    t.test_command_examples(&GuiPreview)?;
    t.test_command_examples(&GuiLog)?;
    t.test_command_examples(&GuiChart)?;
    t.test_command_examples(&GuiButton)?;
    t.test_command_examples(&GuiTextBox)?;
    t.test_command_examples(&GuiCheckbox)?;
    t.test_command_examples(&GuiSwitch)?;
    t.test_command_examples(&GuiRadio)?;
    t.test_command_examples(&GuiSelect)?;
    t.test_command_examples(&GuiSlider)?;
    t.test_command_examples(&GuiNumber)?;
    t.test_command_examples(&GuiDate)?;
    t.test_command_examples(&GuiColor)?;
    t.test_command_examples(&GuiSearch)?;
    t.test_command_examples(&GuiTable)?;
    t.test_command_examples(&GuiTree)?;
    t.test_command_examples(&GuiList)
}
