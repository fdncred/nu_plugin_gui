//! Parses every example of every command, including the ones that open a
//! window and so never run in tests, and every ```nushell block in the README
//! and docs/. A signature that can't take its own example (a closure landing in
//! a string slot) fails here.
//!
//! Commands the test engine lacks (`ls`, `get`, ...) parse as external
//! calls, so only real mismatches with the gui signatures are errors.

#![allow(clippy::result_large_err)]

use std::path::{Path, PathBuf};

use nu_parser::parse;
use nu_plugin::{Plugin, PluginCommand};
use nu_plugin_gui::GuiPlugin;
use nu_plugin_test_support::PluginTest;
use nu_protocol::ShellError;
use nu_protocol::engine::StateWorkingSet;

/// The first parse error in `source` that isn't a missing declaration.
fn parse_error(t: &PluginTest, source: &str) -> Option<String> {
    let mut working_set = StateWorkingSet::new(t.engine_state());
    parse(&mut working_set, None, source.as_bytes(), false);
    // `where` and friends are parser keywords whose commands live in
    // nu-command, which the test engine doesn't have.
    working_set
        .parse_errors
        .iter()
        .map(|e| format!("{e:?}"))
        .find(|e| !e.contains("declaration not found"))
}

#[test]
fn every_example_parses() -> Result<(), ShellError> {
    let t = PluginTest::new("gui", GuiPlugin.into())?;
    let commands: Vec<Box<dyn PluginCommand<Plugin = GuiPlugin>>> = GuiPlugin.commands();
    let failures: Vec<String> = commands
        .iter()
        .flat_map(|command| {
            command.examples().into_iter().filter_map(|example| {
                parse_error(&t, example.example)
                    .map(|err| format!("{}: {}\n    {err}", command.name(), example.example))
            })
        })
        .collect();
    assert!(
        failures.is_empty(),
        "examples that don't parse:\n{}",
        failures.join("\n")
    );
    Ok(())
}

/// Every `.md` file under `dir`, sorted. A missing `dir` has none, as in
/// the published crate, which leaves docs/ out.
fn markdown_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .flat_map(|path| {
            if path.is_dir() {
                markdown_files(&path)
            } else if path.extension().is_some_and(|ext| ext == "md") {
                vec![path]
            } else {
                Vec::new()
            }
        })
        .collect();
    files.sort();
    files
}

/// The ```nushell fenced blocks in `markdown`, each with the line it starts on.
fn nu_blocks(markdown: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (number, line) in markdown.lines().enumerate() {
        let fence = line.trim_start();
        match open.as_mut() {
            Some(_) if fence.starts_with("```") => blocks.extend(open.take()),
            Some((_, block)) => {
                block.push_str(line);
                block.push('\n');
            }
            None if fence == "```nushell" => open = Some((number + 1, String::new())),
            None => {}
        }
    }
    blocks
}

#[test]
fn every_doc_example_parses() -> Result<(), ShellError> {
    let t = PluginTest::new("gui", GuiPlugin.into())?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("README.md")];
    files.extend(markdown_files(&root.join("docs")));
    let mut failures = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("a readable markdown file");
        let name = file.strip_prefix(root).unwrap_or(file).display();
        failures.extend(nu_blocks(&text).into_iter().filter_map(|(line, block)| {
            parse_error(&t, &block).map(|err| format!("{name}:{line}\n{block}    {err}"))
        }));
        // GitHub colors ```nushell but not ```nu, and this test parses only
        // the former, so a ```nu block would go unchecked.
        failures.extend(
            text.lines()
                .enumerate()
                .filter(|(_, line)| line.trim_start() == "```nu")
                .map(|(number, _)| format!("{name}:{}: fence it ```nushell", number + 1)),
        );
    }
    assert!(
        failures.is_empty(),
        "doc examples that don't parse:\n{}",
        failures.join("\n")
    );
    Ok(())
}

#[test]
fn nu_blocks_finds_only_nushell_fences() {
    let markdown =
        "text\n```nushell\nls\n| gui run\n```\n```text\nnot nu\n```\n  ```nushell\n1\n  ```\n";
    assert_eq!(
        nu_blocks(markdown),
        vec![(2, "ls\n| gui run\n".to_string()), (9, "1\n".to_string())]
    );
}
