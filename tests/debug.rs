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

#[test]
fn a_hook_selects_a_table_row_and_its_on_select_hook_runs() -> Result<(), ShellError> {
    let out = eval(
        "([[n]; [a] [b] [c]]
          | gui table --id t --on-select {|s| {action: update, values: {l: $s.values.t.row.n}} }
          | gui label --id l
          | gui bind x {|| {action: update, select: {t: 2}} }
          | gui debug --events [{key: x}]).values",
    )?;
    let values = out.as_record()?;
    assert_eq!(values.get("l"), Some(&Value::test_string("c")));
    let table = values.get("t").map(Value::as_record).transpose()?;
    assert_eq!(
        table.and_then(|t| t.get("index")),
        Some(&Value::test_int(2))
    );
    Ok(())
}

#[test]
fn a_hook_sees_what_the_hooks_before_it_did() -> Result<(), ShellError> {
    // The bind's update runs the table's --on-select hook, whose state
    // record is built after the whole update, so it has the new vars.
    let out = eval(
        "([[n]; [a] [b]]
          | gui table --id t --on-select {|s| {action: update, values: {l: $s.vars.n}} }
          | gui label --id l
          | gui bind x {|| {action: update, select: {t: 1}, vars: {n: set}} }
          | gui debug --events [{key: x}]).values.l",
    )?;
    assert_eq!(out, Value::test_string("set"));
    Ok(())
}

#[test]
fn vars_last_between_hooks() -> Result<(), ShellError> {
    let out = eval(
        "(gui label hi
          | gui bind x {|s| {action: update, vars: {count: $'($s.vars.count?)1'}} }
          | gui debug --events [{key: x} {key: x}]).vars.count",
    )?;
    assert_eq!(out, Value::test_string("11"));
    Ok(())
}

#[test]
fn a_hook_opens_a_dialog_and_moves_focus() -> Result<(), ShellError> {
    let out = eval(
        "gui textbox --id a
         | gui textbox --id b
         | gui bind x {|| {action: update, focus: b, dialog: {title: Help, markdown: '# Keys'}} }
         | gui debug --events [{key: x}]",
    )?;
    let rec = out.as_record()?;
    assert_eq!(rec.get("focused"), Some(&Value::test_string("b")));
    let dialog = rec.get("dialogs").map(Value::as_list).transpose()?;
    let dialog = dialog
        .and_then(|d| d.first())
        .map(Value::as_record)
        .transpose()?;
    assert_eq!(
        dialog.and_then(|d| d.get("title")),
        Some(&Value::test_string("Help"))
    );
    assert_eq!(
        dialog.and_then(|d| d.get("markdown")),
        Some(&Value::test_string("# Keys"))
    );
    Ok(())
}

#[test]
fn select_and_scroll_warn_about_the_wrong_widget() -> Result<(), ShellError> {
    let out = eval(
        "(gui label --id l hi
          | gui bind x {|| {action: update, select: {l: 0}, scroll: {l: 3}, focus: nobody} }
          | gui debug --events [{key: x}]).notices.message",
    )?;
    let messages: Vec<String> = out
        .into_list()?
        .into_iter()
        .map(Value::into_string)
        .collect::<Result<_, _>>()?;
    assert_eq!(
        messages,
        [
            "select: 'l' is a label, not a table, list, select or radio",
            "scroll: 'l' is a label, not a preview",
            "focus: no widget has the id 'nobody'",
        ]
    );
    Ok(())
}

#[test]
fn a_hook_clears_a_table_highlight_with_null() -> Result<(), ShellError> {
    let out = eval(
        "([[n]; [a] [b]]
          | gui table --id t
          | gui bind x {|| {action: update, select: {t: null}} }
          | gui debug --events [{select: t, index: 1} {key: x}]).values.t.index",
    )?;
    assert_eq!(out, Value::test_nothing());
    Ok(())
}

#[test]
fn a_hook_docks_replaces_and_closes_a_panel() -> Result<(), ShellError> {
    // Space toggles the panel, and the table's --on-select hook, run by the
    // same update's select, sees it open and replaces its text.
    let run = |keys: &str| {
        eval(&format!(
            "([[n]; [a] [b]]
              | gui table --id t --on-select {{|s|
                  if $s.panel? != null {{ {{action: update, panel: {{markdown: $s.values.t.row.n}}}} }}
                }}
              | gui bind space {{|s|
                  {{action: update, panel: (if $s.panel? == null {{ {{title: T, markdown: x}} }})}}
                }}
              | gui bind j {{|| {{action: update, select: {{t: 1}}}} }}
              | gui debug --events [{keys}]).panel?"
        ))
    };
    let open = run("{key: space} {key: j}")?;
    let open = open.as_record()?;
    assert_eq!(open.get("markdown"), Some(&Value::test_string("b")));
    assert_eq!(open.get("title"), Some(&Value::test_nothing()));
    assert_eq!(run("{key: space} {key: space}")?, Value::test_nothing());
    Ok(())
}

#[test]
fn a_panel_docked_from_the_start_toggles_like_any_other() -> Result<(), ShellError> {
    // `gui panel` opens the window with the same panel hooks see, so Space
    // closes it first and brings it back for the row highlighted then.
    let run = |keys: &str| {
        eval(&format!(
            "([[n]; [a] [b]]
              | gui table --id t
              | gui bind space {{|s|
                  {{action: update, panel: (if $s.panel? == null {{ {{markdown: $s.values.t.row.n}} }})}}
                }}
              | gui bind j {{|| {{action: update, select: {{t: 1}}}} }}
              | gui panel a --title T
              | gui debug --events [{keys}]).panel?"
        ))
    };
    let first = run("")?;
    assert_eq!(
        first.as_record()?.get("title"),
        Some(&Value::test_string("T"))
    );
    assert_eq!(run("{key: space}")?, Value::test_nothing());
    let back = run("{key: space} {key: j} {key: space}")?;
    assert_eq!(
        back.as_record()?.get("markdown"),
        Some(&Value::test_string("b"))
    );
    Ok(())
}

#[test]
fn a_panel_built_inside_a_child_docks_too() -> Result<(), ShellError> {
    let out = eval("(gui row [(gui label hi | gui panel x)] | gui debug).panel.markdown")?;
    assert_eq!(out, Value::test_string("x"));
    Ok(())
}

#[test]
fn a_badly_shaped_panel_is_an_error() -> Result<(), ShellError> {
    let out = eval(
        "(gui label hi
          | gui bind x {|| {action: update, panel: 'hi'} }
          | gui debug --events [{key: x}]).notices.message.0",
    )?;
    assert_eq!(
        out,
        Value::test_string("panel is {title?: string, markdown: string}")
    );
    Ok(())
}

#[test]
fn search_filters_a_tree_and_opens_the_way_to_matches() -> Result<(), ShellError> {
    let out = eval(
        "({a: {needle: 1, hay: 2}, b: 3, c: {x: 4}}
          | gui search --id s
          | gui tree --id t
          | gui debug --events [{change: s, value: needle}]).widgets.1",
    )?;
    let tree = out.as_record()?;
    assert_eq!(tree.get("nodes"), Some(&Value::test_int(1)));
    assert_eq!(
        tree.get("open"),
        Some(&Value::test_list(vec![Value::test_string("a")]))
    );
    Ok(())
}

#[test]
fn a_sorted_table_shows_its_rows_in_order_and_hooks_step_through_them() -> Result<(), ShellError> {
    let out = eval(
        "[[n]; [2] [3] [1]]
         | gui table --id t
         | gui bind j {|s| {action: update, select: {t: {position: ($s.values.t.position + 1)}}} }
         | gui debug --events [
             {sort: t, column: n, descending: true}
             {select: t, index: 1}
             {key: j}
             {key: j}
             {key: j}
           ]",
    )?;
    let t = out
        .as_record()?
        .get("values")
        .expect("values")
        .as_record()?
        .get("t")
        .expect("t")
        .as_record()?;
    // Shown biggest first: 3 (index 1), 2 (index 0), 1 (index 2). Three
    // steps down from the top stop at the last row shown.
    assert_eq!(t.get("index"), Some(&Value::test_int(2)));
    assert_eq!(t.get("position"), Some(&Value::test_int(2)));
    assert_eq!(t.get("shown"), Some(&Value::test_int(3)));
    Ok(())
}

#[test]
fn unsorting_puts_the_rows_back_in_data_order() -> Result<(), ShellError> {
    let out = eval(
        "([[n]; [2] [1]]
          | gui table --id t
          | gui debug --events [{sort: t, column: n} {select: t, index: 0} {sort: t, column: null}]).values.t.position",
    )?;
    assert_eq!(out, Value::test_int(0));
    Ok(())
}

#[test]
fn a_hook_asks_and_gets_the_answer() -> Result<(), ShellError> {
    let ask = "gui label '' --id said | gui button Delete --id del {|s|
        if $s.event.kind == confirm {
            {action: update, values: {said: $'($s.event.id): ($s.event.message) ($s.event.value)'}}
        } else {
            {action: confirm, message: 'Delete it?'}
        }
    }";
    let waiting = eval(&format!(
        "({ask} | gui debug --events [{{click: del}}]).question"
    ))?;
    assert_eq!(
        waiting.as_record()?.get("message"),
        Some(&Value::test_string("Delete it?"))
    );
    let answered = eval(&format!(
        "({ask} | gui debug --events [{{click: del}} {{confirm: false}}]).values.said"
    ))?;
    assert_eq!(answered, Value::test_string("del: Delete it? false"));
    Ok(())
}

#[test]
fn number_date_and_color_read_what_they_are_given() -> Result<(), ShellError> {
    let out = eval(
        "gui number --id n --max 5 | gui date --id d | gui color --id c
         | gui debug --events [{change: n, value: '7'} {change: d, value: '2026-12-03'} {change: c, value: '#ABC'}]",
    )?;
    let values = out
        .as_record()?
        .get("values")
        .expect("values")
        .as_record()?;
    assert_eq!(values.get("n"), Some(&Value::test_int(5)));
    assert_eq!(values.get("c"), Some(&Value::test_string("#aabbcc")));
    let Some(Value::Date { val, .. }) = values.get("d") else {
        panic!("expected a date, got {:?}", values.get("d"));
    };
    assert_eq!(val.to_civil().date().to_string(), "2026-12-03");
    Ok(())
}

#[test]
fn a_hook_that_sets_a_color_it_cannot_read_warns() -> Result<(), ShellError> {
    let out = eval(
        "gui color --id c --value '#112233'
         | gui button x --id x {|| {action: update, values: {c: blue}} }
         | gui debug --events [{click: x}]",
    )?;
    let rec = out.as_record()?;
    let values = rec.get("values").expect("values").as_record()?;
    assert_eq!(
        values.get("c"),
        Some(&Value::test_string("#112233")),
        "kept"
    );
    let notices = rec.get("notices").expect("notices").as_list()?;
    assert_eq!(notices.len(), 1);
    Ok(())
}

#[test]
fn colored_cells_sort_and_match_by_the_text_they_show() -> Result<(), ShellError> {
    // Escape bytes sort before letters, so sorting by the raw string would
    // put both colored names first.
    let rows = r#"[[name]; ["\e[31mzebra\e[0m"] [apple] ["\e[32mmango\e[0m"]]"#;
    let first = eval(&format!(
        "({rows}
          | gui table --id t
          | gui bind j {{|| {{action: update, select: {{t: {{position: 0}}}}}} }}
          | gui debug --events [{{sort: t, column: name}} {{key: j}}]).values.t.index"
    ))?;
    assert_eq!(first, Value::test_int(1), "apple sorts first");
    for (query, shown) in [("zeb", 1), ("31m", 0)] {
        let out = eval(&format!(
            "({rows} | gui search --id q | gui table --id t
              | gui debug --events [{{change: q, value: '{query}'}}]).widgets.1.visible"
        ))?;
        assert_eq!(out, Value::test_int(shown), "{query}");
    }
    Ok(())
}
