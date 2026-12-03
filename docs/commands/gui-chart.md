# `gui chart`

Add a bar, line, area or pie chart of a table's columns.

A chart of one number column against one label column, with one point, bar or slice per row. Pipe in a table, name its columns with `--x` and `--y`, and pick the look with `--kind`. A chart redraws when its data changes, so it can follow the highlighted row of a [`gui table`](gui-table.md) through `--from`, grow with a stream, or take new rows from a hook on a `gui run --refresh` timer.

## Usage

```text
gui chart [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `source` | `closure(any)`, optional | Closure that turns the --from value or the data into rows. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--color` | `string` | Color of the bars, line or area (pie slices keep the theme's): a name (red, green, blue, primary, danger, muted, ...) or '#rrggbb'. |
| `--kind`, `-k` | `string` | bar (default), line, area or pie. |
| `--x`, `-x` | `string` | Label column. |
| `--y`, `-y` | `string` | Number column. |
| `--title` | `string` | Caption above the chart. |

## Data

A chart takes its rows from its `--from` widget's current value, its `--data`, data piped into its own subexpression, or the pipeline's data, the first of these it has, by the rules in [Data](../data.md). A source closure gets that value and returns the rows. A stream piped in adds points as rows arrive.

The rows are read the way a table reads them:

- A list of records gives one point per record.
- A lone record gives one point per field, with the field names as labels, so `{mon: 3, tue: 5}` charts as two bars.
- A list of plain numbers gives one point per number, labelled by the number itself.

Without `--x`, the labels come from the first column. Without `--y`, the numbers come from the first column whose value in the first row is a number, which can be the label column too. Ints and floats chart as they are, file sizes as bytes and durations as nanoseconds. A row whose `--y` cell isn't a number is left out. When no column of the first row holds a number, or no row has one, the chart shows a short note instead of drawing.

## Value

A chart has no entry in `values`. `gui debug` shows how many rows it has in the `rows` column of its row in `widgets`:

```nushell
{mon: 3, tue: 5, wed: 2} | gui chart --id week | gui debug | get widgets
# => [[id, kind, rows]; [week, chart, 3]]
```

A hook gives the chart new rows with `{action: update, values: {<id>: <rows>}}`. The chart drops its `--from` and its closure, and keeps those rows until a hook sets others. Since a hook can't read a chart's rows back from `values`, keep them in `vars` when it adds to them. See [Hooks](../hooks.md).

## Events

A chart fires no events and takes no hooks.

## Kinds and colors

| `--kind` | Draws |
| --- | --- |
| `bar` | A bar per row, in the order of the rows |
| `line` | A line through the points, with a dot on each |
| `area` | A line with the space under it filled |
| `pie` | A ring with a slice per row, and a legend of the labels beside it |

`--kind` takes any mix of case, so `PIE` works. A name it doesn't know is an error that lists the four.

`--color` colors the bars, the line or the area, and the area's fill is the same color, lighter. Without it, they take the theme's first chart color. Pie slices always take the theme's five chart colors in turn. The color names follow the theme; see [Colors](../colors.md).

A chart is at least 180 pixels tall.

## Examples

From `help gui chart`:

File sizes as bars.

```nushell
ls | where type == file | gui chart --x name --y size | gui run
```

The biggest processes' memory as a pie.

```nushell
ps | sort-by mem -r | first 8 | gui chart --kind pie --x name --y mem | gui run
```

A chart of the series in the highlighted table row:

```nushell
[[name data]; [a [[x y]; [p 1] [q 2]]] [b [[x y]; [r 3]]]]
| gui table --id t --columns [name]
| gui chart --id c --from t {|row| $row.data }
| gui debug --events [{select: t, index: 1}]
| get widgets.1
# => {id: c, kind: chart, from: t, rows: 1}
```

A line chart that adds a point each second and keeps the last 30, holding them in `vars`:

```nushell
gui chart --id pts --kind line --x n --y v | gui run --refresh 1sec {|s|
    let pts = ($s.vars.pts? | default [] | append {n: ($s.vars.pts? | default [] | length), v: (random int 0..100)} | last 30)
    {action: update, values: {pts: $pts}, vars: {pts: $pts}}
}
```

The same hook, run three times by `gui debug`:

```nushell
gui chart --id pts --kind line --x n --y v
| gui debug {|s|
    let pts = ($s.vars.pts? | default [] | append {n: ($s.vars.pts? | default [] | length), v: (random int 0..100)} | last 30)
    {action: update, values: {pts: $pts}, vars: {pts: $pts}}
} --events [{refresh: true} {refresh: true} {refresh: true}]
| get widgets.0.rows
# => 3
```

Disk use by folder, in green:

```nushell
ls | where type == dir | insert bytes {|d| du $d.name | get physical | math sum } | gui chart --x name --y bytes --color green --title 'Disk use' | gui run
```

## See also

- [`gui table`](gui-table.md), whose highlighted row a chart can follow
- [`gui run`](gui-run.md), whose `--refresh` hook can feed a chart
- [Data](../data.md), [Hooks](../hooks.md) and [Colors](../colors.md)
