# `gui radio`

Add a group of radio buttons. Its value is the chosen item, or its index with --index.

A group of round buttons, one per item, with at most one chosen. Every item shows at once, so it suits a few choices. For many, use the dropdown [`gui select`](gui-select.md). The items are the list you pass, or else the widget's data: its `--data`, the value of its `--from` widget, or the pipeline's data. See [Data](../data.md).

## Usage

```text
gui radio [items] [flags]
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
| `--horizontal` | switch | Lay the buttons out side by side. |
| `--on-change` | `closure(any)` | Hook run when the choice changes. |

## Value

`values.<id>` holds the chosen item, or its index with `--index`. It's `null` until you choose an item, which is how it starts without `--selected`. A `--selected` past the last item leaves it `null` too. `--display` changes only what each button shows, and the value is still the whole item:

```nushell
[[name size]; [a 1] [b 2]] | gui radio --id f --display name --selected 1 | gui debug | get values.f
# => {name: b, size: 2}
```

The state record's `selected` reports the choice too, when the radio is the table, tree, list, select or radio used last. See [The state record](../state.md).

A hook sets the choice through `values` with the item or its index. An int is always an index, so for a list of ints, give the index. An item that isn't in the list, or `null`, clears the choice. `{action: update, select: {<id>: 2}}` picks by index as well. Either way the radio's `--on-change` hook runs, as it does for a click.

## Events

Picking an item fires a `select` event, not `change`, and `--on-change` runs with it. The event's `value` is the choice before this one, `null` the first time, so read the new choice from `$s.values.<id>`. After a pick of `large` with `small` chosen, `$s.event` is:

```nushell
{id: size, kind: select, value: small}
```

`gui debug` replays a pick with `{select: <id>, index: 2}`. Picking the item that's already chosen fires nothing.

## Keys and mouse

- Each button is a Tab stop. Enter or Space picks the one with the focus.
- A click picks an item. A click on the chosen item does nothing.
- `--disabled` draws the group greyed out and ignores both.

## Examples

From `help gui radio`:

Pick a size.

```nushell
gui radio [small medium large] --id size --selected 1 | gui button OK {|| {action: submit} } | gui run | get values.size
```

The value is the selected item.

```nushell
(gui radio [small medium large] --id size --selected 2 | gui debug).values.size
```

Items from the pipeline:

```nushell
[small medium large] | gui radio --id size --selected 0 | gui debug | get values.size
# => small
```

A label that follows the choice through `--from`:

```nushell
gui radio [small medium large] --id size --selected 0
| gui label --id shown --from size {|v| $'size: ($v)' }
| gui debug --events [{select: size, index: 2}]
| get values
# => {size: large, shown: "size: large"}
```

A button that picks an item by name:

```nushell
gui radio [small medium large] --id size --selected 0
| gui button Largest --id big {|| {action: update, values: {size: large}} }
| gui debug --events [{click: big}]
| get values.size
# => large
```

## See also

- [`gui select`](gui-select.md), the same choice as a dropdown
- [`gui list`](gui-list.md), items in a list that can also pick several
- [`gui form`](gui-form.md), which shows `--label` above the group
- [The state record](../state.md) and [Hooks](../hooks.md)
