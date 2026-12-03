# `gui`

Build desktop GUIs from composable commands, drawn with GPUI.

The `gui` command family builds desktop windows out of Nushell pipelines. `gui` on its own prints this summary and lists every `gui` command.

Builders add widgets to a `gui` value, containers nest them, and [`gui run`](gui-run.md) opens the window and returns a record when it closes. [`gui debug`](gui-debug.md) runs the same GUI with no window.

```nushell
ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run | get selected.name
```

See [the docs index](../README.md) for every command, grouped by what it does, and for the topic pages: [Building a GUI](../building.md), [Data](../data.md), [Hooks](../hooks.md) and [The state record](../state.md).

## Usage

```text
gui
```

| Input | Output |
| --- | --- |
| `nothing` | `string` |

## Examples

From `help gui`:

Show this help and the list of gui commands.

```nushell
gui
```
