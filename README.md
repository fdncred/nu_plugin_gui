# nu_plugin_gui

The `gui` commands build desktop windows out of Nushell pipelines, the way the `tui` commands build terminal screens. Each builder adds a widget, containers nest them, and `gui run` opens the window and returns a record when it closes. [GPUI](https://www.gpui.rs) draws it, with the widgets from [gpui-kit](https://gpui-kit.com).

```nu
ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run | get selected.name
```

![A file table with a preview pane](docs/screenshots/files.png)

Double-click a row and the window closes and hands that row to the rest of the pipeline.

## Install

`gui` is built against `nu-plugin` 0.117.0, so it loads in Nushell 0.117.x.

Each [release](https://github.com/fdncred/nu_plugin_gui/releases) has binaries for macOS, Linux and Windows, on x86_64 and ARM64. [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) downloads the one for your system into `~/.cargo/bin`:

```nu
cargo binstall nu_plugin_gui
plugin add ~/.cargo/bin/nu_plugin_gui    # nu_plugin_gui.exe on Windows
plugin use gui
```

On any other system, binstall builds from source, as `cargo install nu_plugin_gui` does. So far the plugin has only run on macOS; nobody has run the Linux or Windows binaries yet. On Linux they need `libxcb`, `libxkbcommon`, `libxkbcommon-x11` and `fontconfig`, which desktop systems have.

To build a checkout instead:

```nu
cargo install --path .
plugin add ~/.cargo/bin/nu_plugin_gui
plugin use gui
```

Building on Linux needs `libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig-dev` on Debian and Ubuntu, and `build.rs` names any that are missing.

## Building a GUI

Builders take nothing, a `gui` value or plain data, and return a `gui` value with one more widget. Top-level widgets stack top to bottom. Containers take their children as a list, each built in its own subexpression:

```nu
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

Every widget has an id. Set it with `--id`, or the builder picks one like `table-0`. The ids key `values` in the result, and `--from` and hooks use them to find a widget.

`gui run` blocks until the window closes, and Ctrl-C in the shell closes it. Plain data piped straight into `gui run` opens as a table, so `ps | gui run` works.

`gui debug` runs the same GUI without a window. It replays `--events` and returns what `gui run` would have, plus what each widget shows. The tests use it, and so can scripts:

```nu
gui textbox --id name | gui debug --events [{change: name, value: Ada} {submit: name}] | get selected
# => Ada
```

## In the terminal

`gui run --term` draws the GUI inside the terminal, and the terminal's mouse and keys drive it. It returns the same record a window would.

```nu
ls | gui table | gui run --term | get selected.name
```

The terminal has to show kitty graphics, as kitty, Ghostty, WezTerm, iTerm2 and Rex do, or sixel images. If it shows neither, or there's no GPU to draw with, `gui run --term` opens a normal window.

- The GUI fills the terminal and resizes with it, so `--size` doesn't apply.
- With the `system` theme, the GUI goes dark or light to match the terminal's background, if the terminal reports it.
- A terminal that reports the mouse in pixels gets exact clicks. Other terminals report a cell, and the click lands in the middle of it.
- Terminals don't pass Cmd chords to the program inside them. Bind Ctrl chords for anything that has to work in both places.
- A hook that prints draws over the GUI.

## Commands

| Command | Adds |
| --- | --- |
| `gui` | Help for the family |
| `gui run` | Opens the window and waits. `--title`, `--size`, `--theme`, `--font-size`, `--refresh`, `--no-settings-button`, `--term`, `--snapshot` |
| `gui debug` | Runs without a window and replays `--events` |
| `gui bind` | A key chord that runs a hook |
| `gui menu` | A menu bar with submenus and shortcut keys |
| `gui panel` | Markdown docked on the right when the window opens, which hooks can replace or close |
| `gui row`, `gui column` | Children side by side, or top to bottom. `--scroll` makes a column scroll |
| `gui split` | Resizable panes |
| `gui tab` | A page of a tab bar. Tabs next to each other share one bar |
| `gui box` | A titled, outlined group |
| `gui form` | Inputs as labelled rows |
| `gui label` | Text. `--titlebar` sets the window title and `--status` fills the status bar |
| `gui markdown` | Rendered Markdown |
| `gui image` | An image file |
| `gui progress` | A progress bar |
| `gui separator` | A dividing line with an optional caption |
| `gui preview` | The file or value behind the highlighted row of a table, tree or list, or its own `--data`. A Markdown file shows rendered. `--line-numbers` numbers the lines |
| `gui log` | Lines of text, newest at the bottom |
| `gui chart` | A bar, line, area or pie chart |
| `gui button` | A button that runs a hook |
| `gui textbox` | A text field. `--rows` makes it multi-line, `--password` hides it |
| `gui checkbox`, `gui switch`, `gui radio`, `gui slider` | A checkbox, a toggle switch, radio buttons, a slider |
| `gui select` | A dropdown with a search box |
| `gui search` | A box that filters tables, trees, lists and logs as you type |
| `gui table` | A table with sortable columns that fill its width. A sort, and widths you drag, stay when new rows arrive. `--multi` adds check boxes |
| `gui tree` | Nested data, or a directory with `--walk` |
| `gui list` | Items to pick one or several from |

Every builder takes `--id`, `--focus`, `--width` and `--height`. A size is pixels like `200`, a percent like `'30%'`, or a share of the free space like `'1fr'`. Tables, trees, previews, charts and containers stretch to fill, and the other widgets keep their natural size.

![Tabs, a slider, a switch, radio buttons, a progress bar and a chart](docs/screenshots/tour.png)

## Where a widget's data comes from

A widget that shows data uses the first of these it has:

1. Its own `--data`.
2. The current value of its `--from` widget, passed through its closure if it has one. For a table, tree, list or select, that value is the highlighted row or item.
3. Data piped into the subexpression that built it, as in `gui split [(ls | gui table) (ps | gui table)]`.
4. The pipeline's data.

A preview without `--from` follows the first table, tree or list. Closures run in the shell while the window keeps responding, and their widget shows `loading…` until they return.

```nu
gui textbox --id name | gui label --from name {|n| $'Hello, ($n)!' } | gui run
```

## Hooks

Buttons, `--on-change`, `--on-select`, `--on-submit`, `gui bind`, menu items and the `gui run --refresh` hook all work the same way. The hook gets the state record as `$in`, and as its first parameter if it declares one. What it returns decides what happens:

| Hook returns | Effect |
| --- | --- |
| nothing | No change |
| `{action: submit, selected?: any}` | Closes the window. `gui run` returns that `selected`, or the current selection |
| `{action: quit}` | Closes the window |
| `{action: update, values?: {id: value}, data?: any, title?: string, theme?: light\|dark\|system}` | Sets widget values, replaces the pipeline data, retitles the window, switches the theme. It can also carry the fields in the next table |
| `{action: notify, message: string, level?: info\|success\|warning\|error}` | Shows a toast. It can carry every field `update` takes |
| anything else | Replaces the pipeline data, so every widget showing it redraws |

| Update field | Effect |
| --- | --- |
| `select: {id: index}` | Highlights that row of a table or list, or that item of a select or radio, and scrolls it into view. `null` clears a table's or list's highlight. The widget's `--on-select` hook runs as if you had picked it |
| `scroll: {id: line}` | Scrolls a preview so that line, counted from 1, is in the middle, or at the top when the preview wraps lines (no `--line-numbers`) |
| `focus: id` | Moves the keyboard focus to that widget |
| `dialog: {title?: string, markdown: string}` | Opens a dialog showing the Markdown. Esc or its close button shuts it |
| `panel: {title?: string, markdown: string}` | Docks the Markdown on the right of the window, or replaces what the panel shows. Keys still go to the GUI, so a hook can keep it up to date. `null` or its close button closes it. `gui panel` opens the window with one |
| `vars: {name: value}` | Keeps values for later hooks, which find them in the state record's `vars`. Names not given stay as they were |

Hooks run one at a time, in the order they fired. Each one gets the state as it is when it starts, so it sees what the hooks before it did, even when keys come faster than hooks finish.

A hook that fails shows its error in a red toast, and the window stays open. A hook started by a click, Enter or a double-click, a key bind, a menu item or a check box that runs longer than 0.3 seconds puts a "Working…" popup over the window until it returns, which also keeps clicks from queueing more hooks behind it. Hooks that run as you type, drag a slider or move through rows, and `--refresh` hooks, run without it.

```nu
gui label 0 --id count --size h1
| gui button '+1' {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} }
| gui run
```

Through `values`, a textbox, search or label takes new text, a checkbox or switch a bool, and a slider or progress bar a number. A radio, select or list takes the item or its index, and a tab shows its page when given `true`. A table, tree, log, chart or preview takes the value as new data.

## The state record

Hooks get this record and `gui run` returns it:

| Field | Holds |
| --- | --- |
| `action` | `running` inside a hook, `submit` or `quit` once the window has closed |
| `event` | Inside a hook, `{id, kind, value}` for what fired it |
| `focused` | The id of the widget used last |
| `selected` | What was submitted, or the selection of the table, tree, list, select or radio used last |
| `page` | The page of the first tab bar, if there is one |
| `values` | Each widget's value by id |
| `vars` | What hooks kept with `vars` |
| `panel` | `{title, markdown}` of the docked panel, while one is open |
| `title` | The window title a hook set |

| Widget | Value |
| --- | --- |
| textbox, search | its text |
| checkbox, switch | true or false |
| slider | a number, an int when every bound is an int |
| radio, select | the chosen item, or its index with `--index` |
| table, list | `{index, row}`, plus `checked` with `--multi` |
| tree | `{path, value}` of the highlighted node |
| label, markdown | the text shown |
| progress | the fill, from 0 to 1 |
| log | the lines |
| tab | true while its page shows |

Enter in a one-line textbox submits the window with its text. So does a double-click or Enter on a table or list row, which submits the ticked rows with `--multi`, or the highlighted row when none are ticked. An `--on-submit` hook replaces all of that.

Ticking a box also highlights its row, so one click runs `--on-select` twice. The first run has `event.kind` set to `check`, and its `event.value` has the up-to-date `checked` and the row highlighted before the click.

## Colors

The window draws data in the colors Nushell gives it in the terminal:

- **File names** in `LS_COLORS`, or Nushell's own defaults when it isn't set, as `ls` colors them. That covers the columns pipeline metadata marks as paths (`ls` marks `name`) in rows piped straight in, a `name` column beside a `type` column, list items that show one of those, and every node of `gui tree --walk`. Rows from `--data`, `--items`, `--from`, a source closure or a hook have no metadata, so only the `name` beside `type` rule colors them. `$env.config.ls.use_ls_colors = false` turns it off.
- **Values by type** in `$env.config.color_config`, as `table` draws them: table cells, the values in a data tree's `key: value` labels, and table headers in `header`. An entry that is a closure is skipped.
- **Files in a preview** by their syntax, with bat's grammars and a theme that matches the window. Nushell files (`.nu`, `.nuon`) go through the shell's own `nu-highlight`.
- **ANSI escapes** in a preview, label, log or status line, so `nu-highlight`, `ansi` and `bat --color=always` keep their colors.
- **Code blocks** in `gui markdown`, by their fence's language.

The terminal's red, green, yellow, blue, magenta and cyan come from the window's theme. Any other color that wouldn't stand out against what it's drawn on (less than 3:1 contrast) is made just dark or light enough that it does, keeping its hue, since `LS_COLORS` and `color_config` are usually picked for a dark terminal.

```nu
ls examples | gui split [(gui table --columns [name size]) (gui preview --line-numbers)] | gui run
ps | gui split [(gui table --columns [pid name]) (gui preview {|p| $p | to nuon --indent 2 | nu-highlight })] | gui run
```

![demo regex in the light theme: capture groups lit in their own colors beside a table of the matches](docs/screenshots/regex.png)

## Keys

`gui bind` and menu `key` fields take chords like `cmd-s`, `ctrl+r`, `alt-shift-x`, `f5` or `escape`. `cmd` is the Command key on macOS and the Windows or Super key elsewhere. Esc, Cmd-W or Ctrl-W closes the window, as its close button does, and `gui run` returns with `action: quit`. Cmd-, or Ctrl-, opens the settings and F12 opens the inspector. A bind takes any of these first, and Esc closes an open dropdown, menu or dialog before the window.

## Settings

The button at the right of the status bar, or Cmd-, on macOS and Ctrl-, on Linux and Windows, opens the window's settings: light, dark or system theme, the font size, the text font and the code font (any installed font), whether a `--refresh` hook runs, and the settings button itself. The shortcut opens the settings when the button is hidden, and a window drawn with `--term` gets the button too, since a terminal may not pass the shortcut on.

What you pick, all but the refresh switch, is saved in `nu_plugin_gui.json` in Nushell's config directory (`$env.XDG_CONFIG_HOME/nushell` when that is set), and every later window starts with it. Picking Default for a font forgets the pick. Delete the file to start over.

## Inspector

F12 docks an inspector at the right of the window, and F12 again closes it. On a Mac keyboard, hold fn for F12 unless the function keys are set to work as standard keys. While it is open, the pointer is a crosshair over the GUI, the widget under it gets a blue outline, and the top of the panel shows everything the window knows about that widget:

- **Widget**: its id, command, the containers it is in, every option its builder took, where its data comes from, how many rows it shows, its value as hooks see it in `values`, its selection, the widgets that follow it with `--from`, its hooks, and the GPUI control that draws it with that control's own state.
- **Pointer**: the position in the window and in the widget, the widget's bounds, the keys held, and the last key and click. The last key is named the way `gui bind` takes it.
- **Window**: title, size and scale, theme, fonts, `--refresh`, the focused widget, running hooks and bound keys.

The bottom of the panel is the event log: the events, the hooks and closures they started, and what each returned and how long it took. It shows the widget's entries, or all of them with each one's widget, and it scrolls on its own, so the panel never grows with it. Entries are numbered from when the window opened, oldest at the top. The log keeps the last 200 from the moment the window opens, so the inspector shows what led up to opening it, and a number that doesn't start at 1 means older entries have dropped off. It stays on the newest entry unless you scroll up. Drag the line between the two parts to give either more room.

The GUI keeps working while the inspector is open, so you can click and type and watch the events arrive. Alt-click a widget to pin the panel to it, so the pointer can cross other widgets on the way to the panel; Alt-click it again to let go. A `--password` textbox's text shows as `(hidden)`. The inspector works the same with `--term`.

## Configuration

```nu
$env.config.plugins.gui = {
    theme: system           # light, dark or system
    font_size: 16           # base size in pixels, 6 to 64
    font: 'Inter'           # text font; the theme's own when unset
    mono_font: 'Menlo'      # font of previews and logs; the theme's own when unset
    settings_button: true   # false hides the settings button
}
```

These fill in what you haven't picked in the settings. `gui run --theme`, `--font-size` and `--no-settings-button` override both for one window.

## Limits

- A builder reads its whole input before it returns, because a plugin can't pass an unread stream on to the next command. A list stream stops at 100,000 rows without a warning. A slow or endless stream like `^tail -f log.txt | gui log` blocks until it ends, so return new data from `gui run --refresh` to keep a widget growing.
- Values print with Nushell's default config, so dates and file sizes use the default formats. Asking the shell for its config breaks the plugin connection when the shell is newer than the plugin's crates. Colors come from `$env.config` read as a plain value, which doesn't have that problem.
- Images load from files, not URLs.
- Recent Nushell parses Markdown in `open README.md`. Use `open --raw README.md | gui markdown`.
- `gui tree --walk` reads at most 10,000 entries.

## Demos

`examples/demos.nu` has twelve utilities, from a yes-or-no question up to a system dashboard, plus smaller demos of single features. Load them with `use examples/demos.nu *`.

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
| `demo env` | Environment variables, filtered, each value opened as a tree (records like `config` key by key) with the part you pick shown whole and closures as code |
| `open --raw Cargo.toml \| demo regex` | `explore regex` rebuilt: matches and capture groups lit as you type, a quick reference, and the pattern returned |
| `demo ir { if true { 'yes' } }` | `explore ir` rebuilt: a table of compiled code beside its source, colored as Nushell code, which scrolls to the highlighted instruction's span. `]` follows a call, closure or branch, `[` comes back, `g` jumps to an index. An inspector of every field, docked on the right, follows the highlight, and Space hides it or brings it back |
| `demo disk ~/Downloads` | What takes up a folder, as a chart and a table you can walk into |
| `demo timer 25` | A countdown with Start, Stop and Reset, and a toast at zero |
| `demo git` | Stage and unstage files with their diffs beside them |
| `demo todo` | A to-do list kept in a nuon file |
| `demo rename ~/Pictures` | Find-and-replace renames, plain or regex, previewed before they run |
| `demo theme` | Every kind of control, with a switch between the light and dark themes |
| `demo dashboard` | Memory, CPU per core, processes, disks and network, refreshing itself |
| `demo files`, `form`, `counter`, `clock`, `procs`, `config`, `tour` | One feature each |

The twelve utilities take `--term` to draw in the terminal and `--events` to run without a window. `examples/test-demos.nu` uses `--events` to check each one:

```nu
nu --plugin-config target/no-plugins.msgpackz --plugins '[target/release/nu_plugin_gui]' examples/test-demos.nu
```

`--plugins` doesn't replace a `gui` plugin already added with `plugin add`; Nushell keeps loading that one. `--plugin-config` names a registry file that isn't there, so only this build loads.

To save a demo's window as a picture, the way the screenshots here were drawn, set `$env.GUI_DEMO_SNAPSHOT = {path: shot.png, theme: light, size: [880 544]}` before running it. `theme` and `size` are optional.

## Tests

```nu
cargo test
```

The tests drive every widget through `gui debug`, so they need no display. `tests/parse.rs` parses every command example, including the ones that open a window. `gui run --snapshot out.png` draws a window to a PNG and closes it, for looking at a layout without clicking anything.

## License

MIT
