# `gui list`

Add a scrolling list of items to pick from; check several with --multi.

A column of items with one highlighted. Enter or a double-click picks the highlighted item, closes the window and makes `gui run` return it, much as `tui select` does in the terminal. With `--multi` each item gets a check box, and the window returns the ticked items.

A list works like a one-column [`gui table`](gui-table.md), with the same value, events and keys. Use a table when the rows have several columns to show, [`gui select`](gui-select.md) for a dropdown, and [`gui radio`](gui-radio.md) for a few choices that all show at once.

## Usage

```text
gui list [items] [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `items` | `list<any>`, optional | Items to choose from. Without them, the widget's data. |
| `source` | `closure(any)`, optional | Closure that turns the --from value or the data into items. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--display` | `string` | Record column to show for each item. |
| `--index`, `-i` | switch | Report item indexes instead of items. |
| `--selected` | `int` | Index of the item selected at start. |
| `--multi`, `-m` | switch | Show a check box on each item. |
| `--on-select` | `closure(any)` | Hook run when the highlighted item changes or a --multi box is ticked. |
| `--on-submit` | `closure(any)` | Hook run on double-click or Enter. |

## Data

The items are the `items` argument when you give one. Without it, the list shows its `--from` widget's current value, its `--data`, data piped into its own subexpression, or the pipeline's data, the first of these it has, by the rules in [Data](../data.md). Items you give win over piped data.

- A plain value shows as its text.
- A record shows its `--display` column, or else its first column. The item in the value is still the whole record.
- A lone record becomes one item per field, each a `{column, value}` record, so the list shows the field names.
- `null`, an empty list or no data shows no items.
- A stream piped in adds items while the window is open.

A `source` closure doesn't work on a list. Written without an `items` list before it, the closure lands in the `items` slot and doesn't parse. Written after one, it runs, but the list shows the items and ignores what the closure returns. With `--from` and no items, the list shows the other widget's value as it is.

## Value

`values.<id>` is the same record a table has:

| Field | Holds |
| --- | --- |
| `index` | The highlighted item's place in the items, or `null` |
| `row` | The highlighted item, or `null` |
| `position` | Its place among the items that show after a search, or `null` |
| `shown` | How many items show |
| `checked` | With `--multi` only, the ticked items, in list order |

The item at `--selected` starts highlighted, or the first item when `--selected` is past the end. `--index` doesn't change the value; it changes what the list submits.

```nushell
gui list [apple banana cherry] --id fruit --selected 2 | gui debug | get values.fruit
# => {index: 2, row: cherry, position: 2, shown: 3}
```

A hook moves the highlight with `values: {<id>: <item>}` or `values: {<id>: <index>}` in an `update`. An int is always read as an index, so for a list of numbers, give the index. An item that isn't in the list clears the highlight. `select: {<id>: n}`, `{position: n}` and `null` work as they do for a table. A hook can't give a list new items through `values`; replace the data the list shows instead. See [Hooks](../hooks.md).

## Submitting

Enter or a double-click submits. Without `--on-submit`, the window closes and `gui run` returns one of these as `selected`:

- the highlighted item,
- its index, with `--index`,
- with `--multi`, the ticked items as a list, or their indexes with `--index`. With nothing ticked it is the highlighted item, not a list.

With `--on-submit`, the hook runs instead and the window stays open, unless the hook returns `{action: submit}` or `{action: quit}`.

```nushell
gui list [apple banana cherry] --id fruit --multi | gui debug --events [{check: fruit, index: 2} {check: fruit, index: 0} {submit: fruit}] | get selected
# => [apple, cherry]
```

## Events

A list fires the same three kinds of event as a table. In a hook, `$s.event` is `{id, kind, value}`:

| Kind | Fires when | Hook | `value` |
| --- | --- | --- | --- |
| `select` | The highlighted item changes | `--on-select` | The list's value |
| `check` | A `--multi` box is ticked or unticked | `--on-select` | The list's value, with the new `checked` |
| `submit` | Enter or a double-click | `--on-submit` | What the list would submit |

```nushell
{id: fruit, kind: select, value: {index: 1, row: banana, position: 1, shown: 3}}
```

`gui debug` replays them with `{select: <id>, index: n}`, `{check: <id>, index: n}` and `{submit: <id>}`. Add `on: false` to a `check` to untick the item.

## Keys and mouse

- Up and Down move the highlight.
- A click highlights an item. Enter or a double-click submits it.
- With `--multi`, Space ticks or unticks the highlighted item, unless a [`gui bind`](gui-bind.md) takes Space. A click on a box ticks it and gives the list the keyboard focus, and a quick second click on it unticks it without submitting.
- Esc closes the window, unless a `gui bind` takes `escape`.

## Searching

[`gui search`](gui-search.md) hides the items that don't match. For a record item it looks at every column, not only the one the list shows. When a search hides the highlighted item, the first item that still shows takes the highlight. When nothing matches, nothing is highlighted until you pick an item again.

## Colors

An item that names a file draws in its `LS_COLORS`, as `ls` colors it, and other items take `$env.config.color_config`'s color for their type. See [Colors](../colors.md).

## Examples

From `help gui list`:

Pick a fruit.

```nushell
gui list [apple banana cherry] | gui run | get selected
```

The list's value holds the highlighted item.

```nushell
(gui list [apple banana cherry] --id fruit --selected 1 | gui debug).values.fruit.row
```

Records show their `--display` column, and submit whole:

```nushell
[[name size]; [notes.txt 120] [todo.md 48]]
| gui list --id files --display name
| gui debug --events [{select: files, index: 1} {submit: files}]
| get selected
# => {name: "todo.md", size: 48}
```

With `--index`, a submit returns the item's place, while the value still holds the item:

```nushell
gui list [apple banana cherry] --id fruit --index | gui debug --events [{select: fruit, index: 1} {submit: fruit}] | select selected values.fruit.row
# => {selected: 1, "values.fruit.row": banana}
```

A search matches a record's other columns too:

```nushell
[[name color]; [apple red] [kiwi green]]
| gui search --id q
| gui list --id fruit
| gui debug --events [{change: q, value: green}]
| get values.fruit
# => {index: 1, row: {name: kiwi, color: green}, position: 0, shown: 1}
```

A button that moves the highlight to an item by name:

```nushell
gui list [apple banana cherry] --id fruit
| gui button Cherry {|| {action: update, values: {fruit: cherry}} }
| gui debug --events [{click: button-0}]
| get values.fruit.index
# => 2
```

Tick several file names with Space or a click, then press Enter to get them back as a list:

```nushell
ls | get name | gui list --multi | gui run | get selected
```

## See also

- [`gui table`](gui-table.md), for rows with several columns
- [`gui select`](gui-select.md) and [`gui radio`](gui-radio.md), for other ways to pick one item
- [`gui search`](gui-search.md), which filters the items
- [Data](../data.md), [The state record](../state.md) and [Hooks](../hooks.md)
