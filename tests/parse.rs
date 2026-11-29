//! Parses every example of every command, including the ones that open a
//! window and so never run in tests. A signature that can't take its own
//! example (a closure landing in a string slot) fails here.
//!
//! Commands the test engine lacks (`ls`, `get`, ...) parse as external
//! calls, so only real mismatches with the gui signatures are errors.

#![allow(clippy::result_large_err)]

use nu_parser::parse;
use nu_plugin::{Plugin, PluginCommand};
use nu_plugin_gpui::GpuiPlugin;
use nu_plugin_test_support::PluginTest;
use nu_protocol::ShellError;
use nu_protocol::engine::StateWorkingSet;

#[test]
fn every_example_parses() -> Result<(), ShellError> {
    let t = PluginTest::new("gpui", GpuiPlugin.into())?;
    let mut failures = Vec::new();
    let commands: Vec<Box<dyn PluginCommand<Plugin = GpuiPlugin>>> = GpuiPlugin.commands();
    for command in &commands {
        for example in command.examples() {
            let mut working_set = StateWorkingSet::new(t.engine_state());
            parse(&mut working_set, None, example.example.as_bytes(), false);
            // `where` and friends are parser keywords whose commands live in
            // nu-command, which the test engine doesn't have.
            let real = working_set
                .parse_errors
                .iter()
                .find(|e| !format!("{e:?}").contains("declaration not found"));
            if let Some(err) = real {
                failures.push(format!(
                    "{}: {}\n    {err:?}",
                    command.name(),
                    example.example
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "examples that don't parse:\n{}",
        failures.join("\n")
    );
    Ok(())
}
