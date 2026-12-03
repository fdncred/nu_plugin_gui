# `gui split`

Lay widgets out in resizable panes, side by side or stacked (--vertical).

A split gives each child a pane, with a line between each two panes that you drag to resize them. Use it for a list beside a preview, or for two views that both need room. [`gui row`](gui-row.md) and [`gui column`](gui-column.md) place children the same ways without the lines to drag.

Build each child in its own subexpression. Data piped into one goes to that pane alone, as the second help example shows. See [Data](../data.md).

## Usage

```text
gui split <children> [flags]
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
| `--vertical`, `-v` | switch | Stack the panes top to bottom. |
| `--sizes`, `-s` | `list<any>` | Starting pane sizes: pixels (240), percents ('30%') or shares ('1fr'). Default: equal shares. |

## Layout

- A split always stretches to fill the space it gets.
- A table, preview or other widget that stretches fills its pane, and so does a multi-line textbox.
- A child's own `--width` and `--height` don't apply inside a pane. Size the panes with `--sizes`.
- Splits nest, so a pane can hold a `--vertical` split.

`--sizes` gives the panes their sizes when the window opens:

- With fewer sizes than panes, each pane without one gets `'1fr'`. Sizes past the last pane don't count.
- The last pane always takes the space left over, whatever its size says.
- The split works percents and shares out from the window's width, less any docked panel, or with `--vertical` from the window's height. It doesn't use the space the split itself has, so a split inside a pane works them out from the whole window too.
- No pane gets narrower, or with `--vertical` shorter, than 60 pixels.
- A size that isn't pixels, a percent or a share is an error.

A split has no value and fires no events. Its children keep their own values, by their own ids. `--focus` belongs on a control inside a pane. On the split itself it only sets `focused` in the state record.

## Keys and mouse

- Drag the line between two panes to resize them. No hook runs, and the new sizes aren't in the state record.
- The lines take no keys.

## Examples

From `help gui split`:

A file list beside a preview.

```nushell
ls | gui split --sizes ['40%' '1fr'] [(gui table --columns [name size]) (gui preview)] | gui run
```

Two tables with their own data, one above the other.

```nushell
gui split --vertical [(ls | gui table) (ps | gui table)] | gui run
```

A preview that shows a field of the row highlighted in the table beside it:

```nushell
[[name event]; [a one] [b two]]
| gui split [(gui table --id t) (gui preview --id p {|row| $row.event })]
| gui debug --events [{select: t, index: 1}]
| get widgets.0.children.1.text
# => two
```

Each pane with its own data:

```nushell
gui split --vertical [([[name]; [a] [b]] | gui table --id files) ([[pid]; [1] [2] [3]] | gui table --id procs)]
| gui debug
| get widgets.0.children
| select id rows
| to nuon
# => [[id, rows]; [files, 2], [procs, 3]]
```

A list 240 pixels wide beside a vertical split, with the name of the highlighted file over its preview:

```nushell
[[name]; [notes.txt] [todo.txt]]
| gui split --sizes [240] [
    (gui table --id files)
    (gui split --vertical --sizes ['30%'] [(gui label --id title --from files {|row| $row.name } --size h3) (gui preview --id body)])
]
| gui debug --events [{select: files, index: 1}]
| get values.title
# => todo.txt
```

## See also

- [`gui row`](gui-row.md) and [`gui column`](gui-column.md)
- [`gui preview`](gui-preview.md), which follows the first table, tree or list
- [Building a GUI](../building.md), for sizes
- [Data](../data.md)
