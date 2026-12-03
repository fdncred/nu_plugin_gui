# `gui row`

Lay widgets out side by side.

A row puts its children left to right. Use it for a line of buttons, a few short fields next to each other, or two tables that both need to show. [`gui column`](gui-column.md) stacks children instead, and [`gui split`](gui-split.md) puts them in panes you can resize.

Build each child in its own subexpression, as [Building a GUI](../building.md) shows. A single child works without the brackets, as in `gui row (gui label hi)`.

## Usage

```text
gui row <children> [flags]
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

## Layout

- Widgets that stretch share the row's width equally. They are tables, trees, lists, logs, previews, charts, Markdown, images, splits and tab bars, and a row, column or box with one of those inside.
- Every other widget keeps its natural width: buttons, labels, inputs, and a [`gui form`](gui-form.md), which never stretches.
- `--width` on a child overrides both. Pixels and percents fix its width. `'2fr'` gives it two shares of the free space, where a widget that stretches counts as `'1fr'`.
- When something in the row stretches, the row fills the height it gets, and every child takes the row's full height. Otherwise the row is as tall as its tallest child, and shorter children sit in the middle, top to bottom.
- `--height` on a child sets its height.
- The row itself stretches only when one of its children does.

A row has no value and fires no events. Its children keep their own values, by their own ids. `--focus` belongs on a control inside the row. On the row itself it only sets `focused` in the state record.

## Examples

From `help gui row`:

Two buttons side by side.

```nushell
gui row [(gui button OK {|| {action: submit} } --variant primary) (gui button Cancel {|| {action: quit} })] | gui run
```

Two fields side by side, each with its own value:

```nushell
gui row [(gui textbox --id first --placeholder First) (gui textbox --id last --placeholder Last)]
| gui debug --events [{change: first, value: Ada} {change: last, value: Lovelace}]
| get values | to nuon
# => {first: Ada, last: Lovelace}
```

Two tables with their own data. The left one gets two shares of the width:

```nushell
gui row [
    ([[name]; [a] [b]] | gui table --id left --width '2fr')
    ([[pid]; [1] [2] [3]] | gui table --id right)
]
| gui debug
| get widgets.0.children
| select id rows
| to nuon
# => [[id, rows]; [left, 2], [right, 3]]
```

Wider spacing between buttons:

```nushell
gui row --gap 24 [(gui button Back {|| }) (gui button Next {|| })] | gui run
```

## See also

- [`gui column`](gui-column.md) and [`gui split`](gui-split.md)
- [Building a GUI](../building.md), for containers, ids and sizes
- [Data](../data.md), for data piped into a child
