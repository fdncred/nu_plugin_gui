# `gui table`

Add a table with sortable columns and a highlighted row.

Rows and columns with one row highlighted. You move the highlight with the arrow keys or a click, sort by clicking a header, and pick a row with Enter or a double-click, which closes the window and makes `gui run` return that row. So `ls | gui table | gui run` works as a file picker. With `--multi` each row gets a check box, and the window returns the ticked rows.

The highlighted row also drives other widgets. A [`gui preview`](gui-preview.md) follows it, and any widget built with `--from <id>` shows it or what a closure makes of it. Use [`gui list`](gui-list.md) for one column of items, and [`gui tree`](gui-tree.md) for nested data.

## Usage

```text
gui table [source] [flags]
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
| `--columns`, `-c` | `list<string>` | Show only these columns, in this order. |
| `--multi`, `-m` | switch | Show a check box on each row. |
| `--index`, `-i` | switch | Submit row indexes instead of rows. |
| `--title` | `string` | Caption above the table. |
| `--paths` | `list<string>` | Columns that hold file paths, drawn in their LS_COLORS. Without it, the columns pipeline metadata marks (`ls` marks name). |
| `--on-select` | `closure(any)` | Hook run when the highlighted row changes or a --multi box is ticked. |
| `--on-submit` | `closure(any)` | Hook run on double-click or Enter. |

## Data

A table takes its rows from its `--from` widget, its `--data`, data piped into its own subexpression, or the pipeline's data, the first of these it has. [Data](../data.md) has the general rules. A source closure gets that value as `$in` and returns the rows to show. With `--from` and no closure, the table shows the other widget's current value, so a highlighted record shows as `column` and `value` rows.

What the table makes of the value:

- A list of records shows a column for each key, in the order the keys first appear. A record without one of them gets an empty cell there.
- A list of plain values, such as `[x y z]`, shows one column named `value`.
- A lone record shows one row per field, with the columns `column` and `value`.
- A single string or number shows as one row.
- `null`, an empty list or no data at all shows no rows. The value's `index` and `row` are then `null`.
- A stream piped in adds its rows while the window is open. The sort, the highlighted row and any widths you dragged stay as rows arrive.

Cells show one line each. A `null` cell is empty. A nested record shows as `{record 2 fields}`, a list as `[list 3 items]` and a list of records as `[table 3 rows]`. Dates and file sizes print in the formats your `$env.config` sets.

`--columns` picks and orders the columns. A name that no row has shows as an empty column. The `row` in the value keeps every column, shown or not.

A source closure that fails shows its error above the table, and the table has no rows until the closure runs again and works.

## Value

`values.<id>` is a record:

| Field | Holds |
| --- | --- |
| `index` | The highlighted row's place in the data, whatever the sort and search show. `null` with no highlight |
| `row` | The highlighted row with all its columns, or `null` |
| `position` | The highlighted row's place among the rows that show, after sorting and searching, or `null` |
| `shown` | How many rows show |
| `checked` | With `--multi` only, the ticked rows, in data order |

The first row starts highlighted. `--index` doesn't change the value; it changes what the table submits.

```nushell
[[name size]; [a 1] [b 2]] | gui table --id t | gui debug --events [{select: t, index: 1}] | get values.t
# => {index: 1, row: {name: b, size: 2}, position: 1, shown: 2}
```

A hook changes the table with these fields of an `update`, which [Hooks](../hooks.md) lists in full:

- `values: {<id>: <rows>}` gives the table new rows. The table drops its `--from` and its closure, so it keeps those rows until a hook sets others. The highlight keeps its index, or moves to the last row when there are fewer rows now.
- `select: {<id>: 2}` highlights row 2 of the data, `select: {<id>: {position: 0}}` highlights the first row shown, and `select: {<id>: null}` clears the highlight. An index past the last row clears it too.
- `data: <rows>`, or a hook that returns plain rows, replaces the pipeline's data, which a table without data of its own shows.

## Submitting

Enter or a double-click on a row submits. Without `--on-submit`, the window closes and `gui run` returns one of these as `selected`:

- the highlighted row,
- its index, with `--index`,
- with `--multi`, the ticked rows as a list, or their indexes with `--index`. With nothing ticked it is the highlighted row, not a list.

With `--on-submit`, the hook runs instead and the window stays open, unless the hook returns `{action: submit}` or `{action: quit}`. [The state record](../state.md) has the rest of what `gui run` returns.

```nushell
[[name size]; [a 1] [b 2]] | gui table --id t --index | gui debug --events [{select: t, index: 1} {submit: t}] | select action selected
# => {action: submit, selected: 1}
```

## Events

A table fires three kinds of event. In a hook, `$s.event` is `{id, kind, value}`:

| Kind | Fires when | Hook | `value` |
| --- | --- | --- | --- |
| `select` | The highlighted row changes, by a key, a click, a hook's `select`, or a search that hides it | `--on-select` | The table's value |
| `check` | A `--multi` box is ticked or unticked | `--on-select` | The table's value, with the new `checked` |
| `submit` | Enter or a double-click | `--on-submit` | What the table would submit |

```nushell
{id: t, kind: select, value: {index: 1, row: {name: b, size: 2}, position: 1, shown: 2}}
```

`--on-select` doesn't run for the first row highlighted when the window opens, or for a click on the row that is already highlighted. A click on a `--multi` box also highlights its row, so `--on-select` runs twice. The first run has `kind: check`, and its `value` still has the row highlighted before the click. The second has `kind: select`.

`gui debug` replays these with `{select: <id>, index: n}`, `{check: <id>, index: n}`, `{submit: <id>}` and `{sort: <id>, column: <name>, descending: true}`. Add `on: false` to a `check` to untick the row, and give `sort` a `column: null` to put the rows back in data order. The `index` is always the row's place in the data.

## Keys and mouse

- Up and Down move the highlight one row, and wrap around at the ends. Home and End go to the first and last row, Page Up and Page Down a page at a time.
- A click highlights a row. Enter or a double-click submits it.
- With `--multi`, Space ticks or unticks the highlighted row, unless a [`gui bind`](gui-bind.md) takes Space. A click on a box ticks it and gives the table the keyboard focus. A quick second click on a box unticks it without submitting.
- Esc closes the window, unless a `gui bind` takes `escape`.
- A click on a header sorts by that column. Drag the edge between two headers to resize a column, or double-click the edge to fit the column to its content.

[Keys](../keys.md) has the keys every window shares.

## Sorting and searching

The first click on a header sorts that column from largest to smallest, the second from smallest to largest, and the third puts the rows back in data order. An arrow in the header shows the sort.

A sort compares values, not their text. Numbers and file sizes sort by size, numbers come before strings, and strings sort by character code, so `A` comes before `a`. Empty cells come last when the smallest is first. A cell colored with ANSI escapes sorts by the text it shows.

A sort only changes the order on screen. `index` still counts in data order and `position` counts on screen. The sort stays when new rows arrive or a hook replaces the rows.

[`gui search`](gui-search.md) hides the rows that don't match, and `shown` counts the rest. When it hides the highlighted row, the first row that still shows takes the highlight, and `--on-select` runs. When no row matches, nothing is highlighted, and clearing the search doesn't bring a highlight back until you pick a row. A ticked row that a search hides stays ticked, and a submit still returns it.

## Columns

The columns fill the table's width. When they don't fit, the widest are cut to one width, no narrower than 120 pixels, and their text ends in `…`. Past that, the table scrolls sideways. A column whose first 50 cells are all numbers, file sizes, durations or empty is aligned right.

Widths you drag stay until the table gets different columns.

## Colors

File names draw in their `LS_COLORS`. Those are the columns `--paths` names, or else the ones the pipeline's metadata marks, such as `name` from `ls`. Rows from `--data`, `--from`, a closure or a hook have no metadata, so give `--paths` for those. Other cells take `$env.config.color_config`'s colors by type, the headers take its `header` color, and ANSI escapes in a cell draw as colors. See [Colors](../colors.md).

## Examples

From `help gui table`:

Pick a file.

```nushell
ls | gui table --columns [name type size] | gui run | get selected.name
```

A directory tree that lists the highlighted folder.

```nushell
ls | gui split [(gui tree --walk .) (gui table --from tree-0 {|node| ls $node.name })] | gui run
```

Rows show as a stream produces them.

```nushell
1.. | each {|i| sleep 1sec; {tick: $i, at: (date now)} } | gui table | gui run
```

Color file names that came without pipeline metadata.

```nushell
[[old new]; [a.txt b.txt]] | gui table --paths [old new] | gui run
```

Highlight the second row without a window.

```nushell
([[name size]; [a 1] [b 2]] | gui table --id t | gui debug --events [{select: t, index: 1}]).values.t.row.name
```

Tick two rows and submit them. The ticked rows come back in data order:

```nushell
[[name size]; [a 1] [b 2] [c 3]]
| gui table --id t --multi
| gui debug --events [{check: t, index: 2} {check: t, index: 0} {submit: t}]
| get selected
# => [[name, size]; [a, 1], [c, 3]]
```

Sort by size, largest first. Row 0 stays highlighted and now shows second:

```nushell
[[name size]; [b 2] [c 3] [a 1]] | gui table --id t | gui debug --events [{sort: t, column: size, descending: true}] | get values.t
# => {index: 0, row: {name: b, size: 2}, position: 1, shown: 3}
```

A lone record shows one row per field:

```nushell
{name: nu, version: '0.117'} | gui table --id t | gui debug --events [{select: t, index: 1}] | get values.t.row
# => {column: version, value: "0.117"}
```

A second table that lists the files of the folder highlighted in the first:

```nushell
[[name files]; [src [[file]; [main.rs] [lib.rs]]] [docs [[file]; [README.md]]]]
| gui table --id dirs --columns [name]
| gui table --id files --from dirs {|row| $row.files }
| gui debug --events [{select: dirs, index: 1}]
| get values.files.row
# => {file: "README.md"}
```

A key that steps the highlight down a sorted table:

```nushell
[[n]; [2] [3] [1]]
| gui table --id t
| gui bind j {|s| {action: update, select: {t: {position: ($s.values.t.position + 1)}}} }
| gui debug --events [{sort: t, column: n} {key: j}]
| get values.t
# => {index: 1, row: {n: 3}, position: 2, shown: 3}
```

A status line that follows the highlight:

```nushell
[[name size]; [a 1] [b 2]]
| gui table --id t --on-select {|s| {action: update, values: {status: $'row ($s.values.t.position + 1) of ($s.values.t.shown)'}} }
| gui label --id status --status
| gui debug --events [{select: t, index: 1}]
| get values.status
# => "row 2 of 2"
```

A file list where Enter shows a toast instead of closing the window:

```nushell
ls | gui table --columns [name size] --on-submit {|s| {action: notify, message: $'picked ($s.event.value.name)'} } | gui run
```

## See also

- [`gui list`](gui-list.md), for one column of items
- [`gui tree`](gui-tree.md), for nested data and folders
- [`gui preview`](gui-preview.md), which follows the highlighted row
- [`gui search`](gui-search.md), which filters the rows
- [Data](../data.md), [The state record](../state.md) and [Hooks](../hooks.md)
- [Colors](../colors.md) and [Keys](../keys.md)
