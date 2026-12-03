# `gui separator`

Add a dividing line, optionally with a caption in it.

A thin line in the theme's border color, with an optional caption in its middle. Use it to break a long column into parts. [`gui box`](gui-box.md) draws an outline around a group instead, and [`gui split`](gui-split.md) gives you a line you can drag.

## Usage

```text
gui separator [label] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `label` | `string`, optional | Caption in the line. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--vertical`, `-v` | switch | Draw a vertical line, for use in `gui row`. |

## Layout

- Without `--vertical`, the line runs across the whole width of the column, box or window it's in. `--width` makes it shorter.
- The caption sits in the middle of the line, in small dimmed text.
- With `--vertical`, the line runs top to bottom, as tall as the space it gets in the row. `--height` sets that height.
- A separator has no value, fires no events and takes no keys. `--focus` on it only sets `focused` in the state record.

## Examples

From `help gui separator`:

A captioned rule between two labels.

```nushell
gui label Top | gui separator Details | gui label Bottom | gui run
```

The same GUI without a window. The separator has no entry in `values`:

```nushell
gui label Top | gui separator Details | gui label Bottom | gui debug | get values | to nuon
# => {"label-0": Top, "label-1": Bottom}
```

A vertical separator between two buttons in a row, with `--height 40` setting its length:

```nushell
gui row [(gui button Back {|| }) (gui separator --vertical --height 40) (gui button Next {|| })] | gui run
```

## See also

- [`gui box`](gui-box.md), a titled outline around a group
- [`gui row`](gui-row.md) and [`gui column`](gui-column.md)
- [Building a GUI](../building.md), for `--width` and `--height`
