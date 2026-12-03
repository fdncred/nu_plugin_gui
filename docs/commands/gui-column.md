# `gui column`

Lay widgets out top to bottom.

A column stacks its children top to bottom. The window already stacks its root widgets this way, and so do a tab's page and a box. Use a column to stack widgets inside a row or a split pane, to set the gap between them, or to scroll a long list of controls with `--scroll`.

Build each child in its own subexpression, as [Building a GUI](../building.md) shows.

## Usage

```text
gui column <children> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `children` | `list<any>` | Widgets built in subexpressions. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--gap` | `number` | Pixels between children (default 8). |
| `--scroll` | switch | Scroll when the children don't fit. |

## Layout

- Widgets that stretch share the column's height equally. [`gui row`](gui-row.md#layout) lists them. Every other child keeps its natural height.
- `--height` on a child overrides that. Pixels and percents fix its height. `'2fr'` gives it two shares of the free space, where a widget that stretches counts as `'1fr'`.
- Labels, buttons, checkboxes, switches and radio buttons keep their natural width and sit at the left. Every other child stretches across the column. `--width` on a child sets its width.
- The column itself stretches only when one of its children does.
- `--scroll` adds a scrollbar, and the children scroll up and down when they are taller than the column. Give a `--scroll` column a `--height`, as the example below does, so it has a fixed height to scroll inside.

A column has no value and fires no events. Its children keep their own values, by their own ids. `--focus` belongs on a control inside the column. On the column itself it only sets `focused` in the state record.

## Examples

From `help gui column`:

Two labelled fields side by side.

```nushell
gui row [(gui column [(gui label Name) (gui textbox --id name)]) (gui column [(gui label Email) (gui textbox --id email)])] | gui run
```

The same fields without a window:

```nushell
gui row [(gui column [(gui label Name) (gui textbox --id name)]) (gui column [(gui label Email) (gui textbox --id email)])]
| gui debug --events [{change: name, value: Ada} {change: email, value: ada@example.com}]
| get values | to nuon
# => {"label-0": Name, name: Ada, "label-1": Email, email: "ada@example.com"}
```

Thirty labels in a column 200 pixels tall that scrolls. The children can come from `each`, since a list of `gui` values is a list of children:

```nushell
gui column --scroll --height 200 (1..30 | each {|i| gui label $'Line ($i)' }) | gui run
```

Without a window, the column has all thirty:

```nushell
gui column --scroll --height 200 (1..30 | each {|i| gui label $'Line ($i)' }) | gui debug | get widgets.0.children | length
# => 30
```

A heading over a table in the left pane of a split, beside a preview:

```nushell
ls | gui split [(gui column [(gui label Files --size h3) (gui table)]) (gui preview)] | gui run
```

## See also

- [`gui row`](gui-row.md), [`gui box`](gui-box.md) and [`gui split`](gui-split.md)
- [Building a GUI](../building.md), for containers, ids and sizes
