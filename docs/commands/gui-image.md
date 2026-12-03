# `gui image`

Add an image from a file (png, jpeg, gif, webp, svg, bmp, tiff, ico).

A picture from a file, scaled to fit its space without changing its shape. Give the path as an argument, or let the image follow the highlighted row of a [`gui table`](gui-table.md) or [`gui list`](gui-list.md) through `--from`, which makes an image browser. A hook can point it at another file.

## Usage

```text
gui image [path] [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `path` | `oneof<string, closure(any)>`, optional | Image file, or a closure that returns its path. |
| `source` | `closure(any)`, optional | Closure that turns the --from value into a path. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |

## Data

Without a closure, the image shows the first of these it has:

1. The current value of its `--from` widget, its `--data`, or data piped into the subexpression that built it.
2. The `path` argument.
3. The pipeline's data.

So the `path` argument loses to `--from`, `--data` and data piped into its own subexpression, and wins over the pipeline's data. With a closure, the image shows the path the closure returns for the `--from` value, or else for the data, and ignores the `path` argument. A closure given as the first argument is that closure. [Data](../data.md) has the general rules.

The value becomes a path this way:

- A string is the path.
- A record's `path` column is the path, or else its `name` column, so rows from `ls` work as they are.
- A relative path is under the shell's current directory, and a leading `~` is your home directory.
- A URL isn't loaded.

The image is scaled to fit the widget's width and height, keeping its shape. With no path it shows `no image`, and when the file can't be read or isn't an image, it shows `cannot load` and the path.

## Value

`values.<id>` is the path as it was given, so a relative path stays relative. With no path, such as a row with neither a `path` nor a `name` column, the image has no entry in `values`.

```nushell
gui image docs/screenshots/tour.png --id shot | gui debug | get values.shot
# => "docs/screenshots/tour.png"
```

A hook shows another file with `{action: update, values: {<id>: <path>}}`. When its `--from` widget changes after that, the image follows it again. See [Hooks](../hooks.md).

## Events

An image fires no events, takes no hooks and takes no keys.

## Examples

From `help gui image`:

Show one image.

```nushell
gui image logo.png --width 320 | gui run
```

An image browser.

```nushell
glob *.png | gui split [(gui table) (gui image --from table-0)] | gui run
```

The image follows a list of file names:

```nushell
ls docs/screenshots
| get name
| gui split [(gui list --id pics) (gui image --id shot --from pics)]
| gui debug --events [{select: pics, index: 1}]
| get values.shot
# => "docs/screenshots/disk.png"
```

`ls` rows give their `name` column as the path:

```nushell
ls docs/screenshots
| gui split [(gui table --id t --columns [name size]) (gui image --id shot --from t)]
| gui debug --events [{select: t, index: 2}]
| get values.shot
# => "docs/screenshots/files.png"
```

A closure that builds the path from the row:

```nushell
[[file]; [tour] [form]]
| gui split [(gui table --id t) (gui image --id shot --from t {|row| $'docs/screenshots/($row.file).png' })]
| gui debug --events [{select: t, index: 1}]
| get values.shot
# => "docs/screenshots/form.png"
```

A button that switches between two pictures:

```nushell
gui image docs/screenshots/tour.png --id shot
| gui button Next {|s| {action: update, values: {shot: (if ($s.values.shot | str ends-with tour.png) { 'docs/screenshots/form.png' } else { 'docs/screenshots/tour.png' })}} }
| gui debug --events [{click: button-0}]
| get values.shot
# => "docs/screenshots/form.png"
```

## See also

- [`gui table`](gui-table.md) and [`gui list`](gui-list.md), which an image can follow
- [`gui split`](gui-split.md), which puts the image beside its list
- [Data](../data.md) and [Hooks](../hooks.md)
