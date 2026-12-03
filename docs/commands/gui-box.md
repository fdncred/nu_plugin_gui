# `gui box`

Group widgets inside a titled, outlined box.

A box draws its title above a rounded outline and stacks its children inside it. Use it to set a group of related controls apart from the rest of the window. [`gui separator`](gui-separator.md) draws a single line instead, and [`gui form`](gui-form.md) gives each input its own caption.

Build each child in its own subexpression, as [Building a GUI](../building.md) shows.

## Usage

```text
gui box <title> <children> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `title` | `string` | Box title. |
| `children` | `list<any>` | Widgets inside the box. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |

## Layout

- The title is in dimmed text above the outline.
- Inside the outline, the children stack top to bottom with padding around them, and follow the same size rules as in a [`gui column`](gui-column.md#layout). The space between them is fixed. Use a `gui column` inside the box to set a `--gap`.
- When a child stretches, such as a table, the box stretches to fill the space it gets, and the outline grows with it. Otherwise the box is as tall as what's inside it.

A box has no value and fires no events. Its children keep their own values, by their own ids. `--focus` belongs on a control inside the box. On the box itself it only sets `focused` in the state record.

## Examples

From `help gui box`:

A box of options.

```nushell
gui box Options [(gui checkbox 'Hidden files' --id hidden) (gui switch Recursive --id rec)] | gui run
```

The same box without a window, with the checkbox ticked:

```nushell
gui box Options [(gui checkbox 'Hidden files' --id hidden) (gui switch Recursive --id rec)]
| gui debug --events [{change: hidden, value: true}]
| get values | to nuon
# => {hidden: true, rec: false}
```

A box around a table, which shows the data piped in and stretches the box with it:

```nushell
[[name]; [a] [b] [c]] | gui box Files [(gui table --id t)] | gui debug | get widgets.0.children.0.rows
# => 3
```

## See also

- [`gui column`](gui-column.md), [`gui form`](gui-form.md) and [`gui separator`](gui-separator.md)
- [Building a GUI](../building.md), for containers and sizes
