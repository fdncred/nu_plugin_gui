# `gui select`

Add a dropdown with a search box. Its value is the chosen item, or its index with --index.

A dropdown. It shows the chosen item, or `--placeholder` before you choose one, and a click opens the list of items with a search box. Without `--placeholder` it shows `Select…`. Use it to pick one of many. [`gui radio`](gui-radio.md) shows a few choices at once instead. The items are the list you pass, or else the widget's data: its `--data`, the value of its `--from` widget, or the pipeline's data. See [Data](../data.md).

## Usage

```text
gui select [items] [flags]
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

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--disabled` | switch | Draw the control greyed out and ignore input. |
| `--label` | `string` | Caption shown above the control inside `gui form`. |
| `--display` | `string` | Record column to show for each item. |
| `--index`, `-i` | switch | Report item indexes instead of items. |
| `--selected` | `int` | Index of the item selected at start. |
| `--placeholder` | `string` | Text shown before a choice is made. |
| `--on-change` | `closure(any)` | Hook run when the choice changes. |

## Value

`values.<id>` holds the chosen item, or its index with `--index`. It's `null` until you choose an item, which is how it starts without `--selected`. A `--selected` past the last item leaves it `null` too. `--display` changes only what the dropdown shows, and the value is still the whole item:

```nushell
[[name size]; [notes.txt 120] [todo.md 48]] | gui select --id file --display name --selected 1 | gui debug | get values.file
# => {name: "todo.md", size: 48}
```

The state record's `selected` reports the choice too, when the select is the table, tree, list, select or radio used last. See [The state record](../state.md).

A hook sets the choice through `values` with the item or its index. An int is always an index, so for a list of ints, give the index. An item that isn't in the list, or `null`, clears the choice. `{action: update, select: {<id>: 2}}` picks by index as well. Either way the select's `--on-change` hook runs, as it does for a pick in the list.

## Events

Picking an item fires a `select` event, not `change`, and `--on-change` runs with it. The event's `value` is the choice before this one, `null` the first time, so read the new choice from `$s.values.<id>`. After a pick of `nuon` with `csv` chosen, `$s.event` is:

```nushell
{id: fmt, kind: select, value: csv}
```

`gui debug` replays a pick with `{select: <id>, index: 2}`. Picking the item that's already chosen fires nothing.

## Keys and mouse

- Tab moves the focus to the dropdown. Enter or the up and down keys then open it.
- A click opens the list. Typing in its search box narrows the items.
- In the open list, the up and down keys move through the items, Enter picks the highlighted one, and a click picks the one under the pointer.
- Esc closes the open list and keeps the choice. With the list closed, Esc closes the window; see [Keys](../keys.md).
- `--disabled` draws it greyed out, and it doesn't open.

## Examples

From `help gui select`:

Pick a file from a dropdown.

```nushell
ls | gui select --display name --placeholder 'Pick a file' --id file | gui button Open {|s| {action: submit, selected: $s.values.file} } | gui run | get selected.name
```

With --index the value is the position.

```nushell
(gui select [csv json nuon] --index --selected 1 --id fmt | gui debug).values.fmt
```

The help example's button, with records in place of `ls`:

```nushell
[[name size]; [notes.txt 120] [todo.md 48]]
| gui select --id file --display name --placeholder 'Pick a file'
| gui button Open --id open {|s| {action: submit, selected: $s.values.file} }
| gui debug --events [{select: file, index: 0} {click: open}]
| get selected.name
# => notes.txt
```

A label that follows the choice through `--from`:

```nushell
gui select [csv json nuon] --id fmt --selected 0
| gui label --id ext --from fmt {|f| $'saves as .($f)' }
| gui debug --events [{select: fmt, index: 2}]
| get values
# => {fmt: nuon, ext: "saves as .nuon"}
```

A button that clears the choice, so the placeholder shows again:

```nushell
gui select [csv json nuon] --id fmt --selected 1
| gui button Clear --id clear {|| {action: update, values: {fmt: null}} }
| gui debug --events [{click: clear}]
| get values.fmt
# => null
```

## See also

- [`gui radio`](gui-radio.md), the same choice with every item showing
- [`gui list`](gui-list.md), items in a list that can also pick several
- [`gui form`](gui-form.md), which shows `--label` above the dropdown
- [The state record](../state.md) and [Hooks](../hooks.md)
