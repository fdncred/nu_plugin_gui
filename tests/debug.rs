//! End-to-end checks of the interaction model through `gui debug`: real
//! closures, real hooks, no window.

#![allow(clippy::result_large_err)]

use nu_plugin_gui::GuiPlugin;
use nu_plugin_test_support::PluginTest;
use nu_protocol::{ShellError, Span, Value};

fn eval(source: &str) -> Result<Value, ShellError> {
    let mut t = PluginTest::new("gui", GuiPlugin.into())?;
    t.eval(source)?.into_value(Span::test_data())
}

#[test]
fn button_hook_updates_a_label() -> Result<(), ShellError> {
    // The test engine has only core commands, so the hook appends a digit
    // instead of doing arithmetic with `into int`.
    let out = eval(
        "(gui label 0 --id count
          | gui button more {|s| {action: update, values: {count: $'($s.values.count)1'}} }
          | gui debug --events [{click: button-0} {click: button-0}]).values.count",
    )?;
    assert_eq!(out, Value::test_string("011"));
    Ok(())
}

#[test]
fn submit_closes_and_ignores_later_events() -> Result<(), ShellError> {
    let out = eval(
        "gui textbox --id name
         | gui debug --events [{change: name, value: nu} {submit: name} {change: name, value: other}]",
    )?;
    let rec = out.as_record()?;
    assert_eq!(rec.get("action"), Some(&Value::test_string("submit")));
    assert_eq!(rec.get("selected"), Some(&Value::test_string("nu")));
    assert_eq!(rec.get("closed"), Some(&Value::test_bool(true)));
    Ok(())
}

#[test]
fn from_closure_follows_a_textbox() -> Result<(), ShellError> {
    let out = eval(
        "(gui textbox --id name
          | gui label --id hello --from name {|n| $'Hello, ($n)!' }
          | gui debug --events [{change: name, value: Ada}]).values.hello",
    )?;
    assert_eq!(out, Value::test_string("Hello, Ada!"));
    Ok(())
}

#[test]
fn table_selection_drives_a_preview_closure() -> Result<(), ShellError> {
    let out = eval(
        "([[name event]; [a one] [b two]]
          | gui split [(gui table --id t) (gui preview --id p {|row| $row.event })]
          | gui debug --events [{select: t, index: 1}]).widgets.0.children.1.text",
    )?;
    assert_eq!(out, Value::test_string("two"));
    Ok(())
}

#[test]
fn a_previews_own_data_wins_over_the_table_it_would_follow() -> Result<(), ShellError> {
    let out = eval(
        "([[name event]; [a one] [b two]]
          | gui split [(gui table --id t) (gui preview --id p --data 'its own text')]
          | gui debug --events [{select: t, index: 1}]).widgets.0.children.1.text",
    )?;
    assert_eq!(out, Value::test_string("its own text"));
    Ok(())
}

#[test]
fn a_hook_sets_a_previews_text_and_a_selection_keeps_it() -> Result<(), ShellError> {
    let out = eval(
        "([[name]; [a] [b]]
          | gui split [(gui table --id t) (gui preview --id p --data start)]
          | gui textbox --id q --on-change {|s| {action: update, values: {p: $'typed ($s.values.q)'}} }
          | gui debug --events [{change: q, value: x} {select: t, index: 1}]).widgets.0.children.1.text",
    )?;
    assert_eq!(out, Value::test_string("typed x"));
    Ok(())
}

#[test]
fn notify_is_recorded() -> Result<(), ShellError> {
    let out = eval(
        "(gui button Save {|| {action: notify, message: Saved, level: success} }
          | gui debug --events [{click: button-0}]).notices.0",
    )?;
    let rec = out.as_record()?;
    assert_eq!(rec.get("level"), Some(&Value::test_string("success")));
    assert_eq!(rec.get("message"), Some(&Value::test_string("Saved")));
    Ok(())
}

#[test]
fn hook_errors_become_error_notices() -> Result<(), ShellError> {
    let out = eval(
        "(gui button Boom {|| error make {msg: kaboom} }
          | gui debug --events [{click: button-0}]).notices.0.level",
    )?;
    assert_eq!(out, Value::test_string("error"));
    Ok(())
}

#[test]
fn search_filters_tables() -> Result<(), ShellError> {
    let out = eval(
        "([[name]; [apple] [banana] [cherry]]
          | gui search --id q
          | gui table --id t
          | gui debug --events [{change: q, value: an}]).widgets.1.visible",
    )?;
    assert_eq!(out, Value::test_int(1));
    Ok(())
}

#[test]
fn hook_data_replaces_shared_rows() -> Result<(), ShellError> {
    let out = eval(
        "([[name]; [a]]
          | gui table --id t
          | gui bind ctrl-r {|| [[name]; [x] [y]] }
          | gui debug --events [{key: Ctrl+R}]).widgets.0.rows",
    )?;
    assert_eq!(out, Value::test_int(2));
    Ok(())
}

#[test]
fn tabs_report_their_page() -> Result<(), ShellError> {
    let out = eval(
        "gui tab One [(gui label a)] | gui tab Two [(gui label b)]
         | gui debug --events [{page: tab-1, index: 1}]",
    )?;
    let rec = out.as_record()?;
    assert_eq!(rec.get("page"), Some(&Value::test_int(1)));
    let values = rec.get("values").map(|v| v.as_record()).transpose()?;
    assert_eq!(
        values.and_then(|v| v.get("tab-1")),
        Some(&Value::test_bool(true))
    );
    Ok(())
}

#[test]
fn unknown_from_is_an_error() {
    assert!(eval("gui label --from nope | gui debug").is_err());
}

#[test]
fn from_cycle_is_an_error() {
    assert!(eval("gui label --id a --from b | gui label --id b --from a | gui debug").is_err());
}

#[test]
fn children_with_the_same_generated_id_are_renumbered() -> Result<(), ShellError> {
    let out =
        eval("(gui row [(gui button A) (gui button B)] | gui debug).widgets.0.children.1.id")?;
    assert_eq!(out, Value::test_string("button-1"));
    Ok(())
}

#[test]
fn search_moves_the_highlight_off_hidden_rows() -> Result<(), ShellError> {
    // The first row starts highlighted; filtering it out must not leave a
    // hidden row to submit.
    let out = eval(
        "([[n]; [alpha] [beta] [gamma]]
          | gui search --id find --for [t]
          | gui table --id t
          | gui debug --events [{change: find, value: gamma} {submit: t}]).selected.n",
    )?;
    assert_eq!(out, Value::test_string("gamma"));
    Ok(())
}
