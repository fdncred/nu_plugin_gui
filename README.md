# nu_plugin_gui

The `gui` commands build desktop windows out of Nushell pipelines, the way the `tui` commands build terminal screens. Each builder adds a widget, containers nest them, and `gui run` opens the window and returns a record when it closes. [GPUI](https://www.gpui.rs) draws it, with the widgets from [gpui-kit](https://gpui-kit.com).

```nushell
ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run | get selected.name
```

![A file table with a preview pane](docs/screenshots/files.png)

Double-click a row and the window closes and hands that row to the rest of the pipeline.

## Install

`gui` is built against `nu-plugin` 0.117.0, so it loads in Nushell 0.117.x.

Each [release](https://github.com/fdncred/nu_plugin_gui/releases) has binaries for macOS, Linux and Windows, on x86_64 and ARM64. [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) downloads the one for your system into `~/.cargo/bin`. Where there isn't one, it builds from source, as `cargo install nu_plugin_gui` does:

```nushell
cargo binstall nu_plugin_gui
plugin add ~/.cargo/bin/nu_plugin_gui    # nu_plugin_gui.exe on Windows
plugin use gui
```

Building from source needs Rust 1.100 or newer. To build a checkout, run `cargo install --path .` and then the same `plugin add` and `plugin use`. On Linux the plugin needs `libxcb`, `libxkbcommon`, `libxkbcommon-x11` and `fontconfig`. Building there needs `libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig-dev` on Debian and Ubuntu, and `build.rs` names any that are missing.

So far the GUI has been opened only on macOS. On Windows 10 the plugin builds and its tests pass, and on Linux it has only been checked with clippy.

## A first GUI

```nushell
gui label 'Sign in' --size h2
| gui form [
    (gui textbox --id name --label Name)
    (gui textbox --id pass --label Password --password)
    (gui select [admin user guest] --id role --label Role)
]
| gui checkbox 'Remember me' --id remember
| gui row [(gui button 'Sign in' --variant primary {|| {action: submit} }) (gui button Cancel {|| {action: quit} })]
| gui run
| get values
```

![A sign-in form](docs/screenshots/form.png)

The ids key `values` in the record `gui run` returns. Buttons, binds, menus and `--on-change` closures are hooks: each gets that record and returns what should happen next.

```nushell
gui label 0 --id count --size h1
| gui button '+1' {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} }
| gui run
```

`gui run --term` draws the same GUI inside a terminal that shows kitty graphics or sixel. `gui debug` runs it with no window and replays events, for tests and scripts:

```nushell
gui textbox --id name | gui debug --events [{change: name, value: Ada} {submit: name}] | get selected
# => Ada
```

![Tabs, a slider, a switch, radio buttons, a progress bar and a chart](docs/screenshots/tour.png)

## Documentation

The [docs](docs/README.md) cover every command on its own page, and these topics:

- [Building a GUI](docs/building.md): containers, ids and sizes
- [Data](docs/data.md): where a widget's data comes from, and streams
- [Hooks](docs/hooks.md) and [the state record](docs/state.md)
- [Colors](docs/colors.md), [keys](docs/keys.md) and [configuration](docs/configuration.md)
- [The inspector](docs/inspector.md), which F12 opens
- [In the terminal](docs/terminal.md) and [limits](docs/limits.md)

| Commands | |
| --- | --- |
| Running | [`gui`](docs/commands/gui.md), [`run`](docs/commands/gui-run.md), [`debug`](docs/commands/gui-debug.md) |
| Layout | [`row`](docs/commands/gui-row.md), [`column`](docs/commands/gui-column.md), [`split`](docs/commands/gui-split.md), [`tab`](docs/commands/gui-tab.md), [`box`](docs/commands/gui-box.md), [`form`](docs/commands/gui-form.md), [`separator`](docs/commands/gui-separator.md), [`panel`](docs/commands/gui-panel.md) |
| Text and data | [`label`](docs/commands/gui-label.md), [`markdown`](docs/commands/gui-markdown.md), [`table`](docs/commands/gui-table.md), [`tree`](docs/commands/gui-tree.md), [`list`](docs/commands/gui-list.md), [`log`](docs/commands/gui-log.md), [`preview`](docs/commands/gui-preview.md), [`chart`](docs/commands/gui-chart.md), [`image`](docs/commands/gui-image.md), [`progress`](docs/commands/gui-progress.md) |
| Inputs | [`button`](docs/commands/gui-button.md), [`textbox`](docs/commands/gui-textbox.md), [`number`](docs/commands/gui-number.md), [`slider`](docs/commands/gui-slider.md), [`checkbox`](docs/commands/gui-checkbox.md), [`switch`](docs/commands/gui-switch.md), [`radio`](docs/commands/gui-radio.md), [`select`](docs/commands/gui-select.md), [`date`](docs/commands/gui-date.md), [`color`](docs/commands/gui-color.md), [`search`](docs/commands/gui-search.md) |
| Keys and menus | [`bind`](docs/commands/gui-bind.md), [`menu`](docs/commands/gui-menu.md) |

## Demos

Each demo has its own file in `examples`, so `demo timer` is in `examples/timer.nu`. Load one with `use examples/timer.nu *`, or all of them with `use examples/demos.nu *`.

<p>
  <img src="docs/screenshots/disk.png" width="49%" alt="demo disk: a chart and a table of what takes up a folder">
  <img src="docs/screenshots/git.png" width="49%" alt="demo git: changed files with the diff of the highlighted one">
  <img src="docs/screenshots/rename.png" width="49%" alt="demo rename: find and replace on file names, previewed">
  <img src="docs/screenshots/todo.png" width="49%" alt="demo todo: a to-do list kept in a nuon file">
</p>

| Demo | What it is |
| --- | --- |
| `demo confirm 'Delete it?'` | A yes-or-no question that returns a bool |
| `ls \| demo pick` | Pick a row, or several with `--multi`, from anything piped in |
| `demo convert 1.5 GiB` | A file size in every unit, as you type |
| `demo env` | Environment variables, each value opened as a tree, with closures shown as code |
| `open --raw Cargo.toml \| demo regex` | `explore regex` rebuilt: matches and capture groups lit as you type, a quick reference, and the pattern returned |
| `demo ir { if true { 'yes' } }` | `explore ir` rebuilt: compiled code beside its source, which scrolls to the highlighted instruction. `]` follows a call or branch, `[` comes back, `g` jumps to an index, and Space hides the inspector of every field |
| `demo disk ~/Downloads` | What takes up a folder, as a chart and a table you can walk into |
| `demo timer 25` | A countdown with Start, Stop and Reset, and a toast at zero |
| `demo git` | Stage and unstage files with their diffs beside them |
| `demo todo` | A to-do list kept in a nuon file |
| `demo rename ~/Pictures` | Find-and-replace renames, plain or regex, previewed before they run |
| `demo theme` | Every kind of control, with a switch between the light and dark themes |
| `demo dashboard` | Memory, CPU per core, processes, disks and network, refreshing itself |
| `demo files`, `form`, `counter`, `clock`, `procs`, `config`, `tour` | One feature each |

The 13 utilities above the last row take `--term` to draw in the terminal and `--events` to run without a window. `examples/test-demos.nu` uses `--events` to check each one:

```nushell
nu --plugin-config target/no-plugins.msgpackz --plugins '[target/release/nu_plugin_gui]' examples/test-demos.nu
```

`--plugin-config` names a registry file that isn't there, so only this build loads. A `gui` plugin you added with `plugin add` would load instead of it otherwise.

To save a demo's window as a picture, the way the screenshots here were made, set `$env.GUI_DEMO_SNAPSHOT = {path: shot.png, theme: light, size: [880 544]}` before running it. `theme` and `size` are optional.

## Tests

```nushell
cargo test
```

The tests drive every widget through `gui debug`, so they need no display. `tests/parse.rs` parses every command's examples and every `nushell` block in this README and `docs/`. `gui run --snapshot out.png` draws a window to a PNG and closes it, for checking a layout by eye.

## License

MIT
