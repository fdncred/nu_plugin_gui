# `gui run`

Open a window for a composed GUI and wait until it closes; return its final state.

Opens the GUI that the builders before it made, and waits until the window closes. It returns the [state record](../state.md): what was submitted or selected, and every widget's value. Plain data piped straight in opens as a table, so `ps | gui run` works with no builder.

Ctrl-C in the shell closes the window too.

## Usage

```text
gui run [hook] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `record` |
| `gui` | `record` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `hook` | `closure(any)`, optional | Hook run on every --refresh tick; receives the state record. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--title`, `-t` | `string` | Window title (default: a --titlebar label, else 'nu'). |
| `--size`, `-s` | `list<int>` | Window [width height] in pixels. |
| `--refresh`, `-r` | `duration` | How often to run the hook (e.g. 1sec). |
| `--theme` | `string` | light, dark or system. |
| `--font-size` | `number` | Base font size in pixels (default 16). |
| `--no-settings-button` | switch | Hide the settings button; Cmd-, (Ctrl-, on Linux and Windows) still opens the settings. |
| `--term` | switch | Draw the GUI in the terminal with kitty graphics or sixel; open a window when the terminal can't. |
| `--snapshot` | `path` | Render the window to this PNG once it has drawn, then close it. |

## Result

`gui run` returns `{action, focused, selected, values, vars}`, plus `page`, `panel` and `title` when they apply. See [The state record](../state.md) for each field and each widget's value.

- `action` is `submit` when a hook submitted, or when Enter or a double-click on a row, a one-line textbox or a number field did.
- `action` is `quit` when a hook quit, or when you closed the window with Esc, Cmd-W, Ctrl-W, its close button or Ctrl-C in the shell.

```nushell
let result = ls | gui table | gui run
if $result.action == submit { $result.selected.name }
```

## Refreshing

`--refresh` runs the `hook` closure on a timer, for as long as the window is open. The hook gets the state record and returns what any [hook](../hooks.md) returns, so plain data replaces the pipeline's data and every widget that shows it redraws. The settings dialog has a switch that pauses it.

```nushell
ps | gui table --id procs | gui run --refresh 2sec {|| ps }
```

Without `--refresh`, the `hook` closure never runs, and `--refresh` without a hook is an error. [`gui debug`](gui-debug.md) runs it for each `{refresh: true}` event.

## Window size, title and theme

- `--size [width height]` sets the window's size in pixels. Without it, a window that shows data, such as a table or preview, opens at 1000 by 680. A window of controls opens 560 wide and 96 high plus 48 for each control, from 180 to 720.
- `--title` sets the title. Without it the title is the text of a `gui label --titlebar`, or `nu`. A hook can retitle the window with `{action: update, title: ...}`.
- `--theme` and `--font-size` override the settings dialog and `$env.config.plugins.gui` for this window. See [Configuration](../configuration.md).
- `--no-settings-button` hides the button at the right of the status bar. Cmd-, on macOS, or Ctrl-, elsewhere, still opens the settings.

## In the terminal

`--term` draws the GUI inside the terminal, with kitty graphics or sixel, and the terminal's mouse and keys drive it. A terminal that shows neither gets a window. See [In the terminal](../terminal.md).

## Snapshots

`--snapshot out.png` opens the window, draws it, saves it as a PNG and closes it, and `gui run` returns with `action: quit`. It's for checking a layout without clicking anything. If the PNG can't be saved, the error goes to stderr and the window still closes.

```nushell
ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run --size [880 544] --theme light --snapshot files.png
```

## Inspector

F12 docks the [inspector](../inspector.md) at the right of the window. It shows everything the window knows about the widget under the pointer, and logs every event and hook.

## Examples

From `help gui run`:

Pick a file and get its name.

```nushell
ls | gui table | gui run | get selected.name
```

Plain data opens in a table.

```nushell
ps | gui run
```

A process list that refreshes every two seconds.

```nushell
ps | gui table --id procs | gui run --refresh 2sec {|| ps }
```

Draw the GUI in the terminal; click and type there.

```nushell
ls | gui table | gui run --term
```

Ask a question and get a bool:

```nushell
gui label 'Delete the build folder?'
| gui row [(gui button Yes --variant primary {|| {action: submit, selected: true} }) (gui button No {|| {action: submit, selected: false} })]
| gui run --title Confirm --size [320 140]
| get selected
```

A clock whose label updates every second:

```nushell
gui label (date now | format date '%T') --id now --size h1
| gui run --refresh 1sec {|| {action: update, values: {now: (date now | format date '%T')}} }
```

## See also

- [`gui debug`](gui-debug.md), the same GUI with no window
- [Building a GUI](../building.md), [Hooks](../hooks.md) and [The state record](../state.md)
- [Configuration](../configuration.md), [Keys](../keys.md), [In the terminal](../terminal.md) and [Inspector](../inspector.md)
