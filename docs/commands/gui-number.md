# `gui number`

Add a number field with - and + buttons.

A field for a number, with `-` and `+` buttons beside it. It takes only the characters a number uses, and its value never goes past `--min` or `--max`. Use [`gui slider`](gui-slider.md) to pick from a range by dragging, or [`gui textbox`](gui-textbox.md) for any text.

## Usage

```text
gui number [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--disabled` | switch | Draw the control greyed out and ignore input. |
| `--label` | `string` | Caption shown above the control inside `gui form`. |
| `--min` | `number` | Lowest value. |
| `--max` | `number` | Highest value. |
| `--step` | `number` | How far - and + move it (default 1). |
| `--value` | `number` | Starting value. |
| `--placeholder` | `string` | Hint shown while empty. |
| `--on-change` | `closure(any)` | Hook run after each edit or step. |
| `--on-submit` | `closure(any)` | Hook run when Enter is pressed. |

## Value

`values.<id>` holds an int when every number you give the flags is an int, and a float otherwise. It's `null` while the field is empty, which is how it starts without `--value`:

```nushell
(gui number --id n --value 3 --step 0.5 | gui debug).values.n
# => 3.0
```

A number past `--min` or `--max` counts as that bound, whether it comes from `--value`, typing or a hook. An int field rounds a fraction from a hook to the nearest int. `--min` above `--max`, or a `--step` of 0 or less, is an error.

A hook sets the number by returning `{action: update, values: {<id>: 8}}`, with a number or its text such as `'8'`. Anything else, `null` included, empties the field without a warning. A hook that sets the number doesn't run `--on-change`.

## Events

Each edit fires a `change` event, and so does each step of the buttons or the arrow keys. `--on-change` runs with it. The value is already inside the bounds, so typing 25 into a field with `--max 10` gives:

```nushell
{id: n, kind: change, value: 10}
```

`gui debug` replays an edit with `{change: <id>, value: 25}`, a number or its text. Text that isn't a number gives `null`, as an empty field does.

Enter fires a `submit` event with the number, which `gui debug` replays with `{submit: <id>}`:

```nushell
{id: n, kind: submit, value: 4}
```

## Keys and mouse

- Tab or a click moves the focus into the field.
- The `-` and `+` buttons, and the up and down keys, step the number by `--step`.
- The field takes only a number's characters. An int field takes no decimal point.
- A number typed past a bound counts as the bound at once, and the field shows the bound once it loses the focus.
- Enter submits, as the next section says.
- `--disabled` draws it greyed out and takes no typing.

## Submitting

Enter without `--on-submit` closes the window. `gui run` then returns `action: submit` with the number as `selected`, or `null` when the field is empty:

```nushell
gui number --id n --value 4 | gui debug --events [{submit: n}] | select action selected
# => {action: submit, selected: 4}
```

With `--on-submit`, Enter runs that hook instead, and the window stays open. See [The state record](../state.md) for how each widget submits.

## Examples

From `help gui number`:

Ask how many.

```nushell
gui form [(gui number --id copies --min 1 --max 99 --value 1 --label Copies)] | gui run | get values.copies
```

A number past --max counts as --max.

```nushell
(gui number --id n --max 10 | gui debug --events [{change: n, value: 25}]).values.n
```

A total that follows the field through `--from`:

```nushell
gui number --id qty --min 1 --max 99 --value 1
| gui label --id total --from qty {|n| $'Total: ($n * 4) USD' }
| gui debug --events [{change: qty, value: 3}]
| get values
# => {qty: 3, total: "Total: 12 USD"}
```

A button that doubles the number, which stops at `--max`:

```nushell
gui number --id n --max 10 --value 4
| gui button Double --id double {|s| {action: update, values: {n: ($s.values.n * 2)}} }
| gui debug --events [{click: double} {click: double}]
| get values.n
# => 10
```

A button that empties the field:

```nushell
gui number --id n --value 4
| gui button Clear --id clear {|| {action: update, values: {n: null}} }
| gui debug --events [{click: clear}]
| get values.n
# => null
```

## See also

- [`gui slider`](gui-slider.md), a number picked by dragging
- [`gui form`](gui-form.md), which shows `--label` above the field
- [The state record](../state.md) and [Hooks](../hooks.md)
