# `gui slider`

Add a slider. Its value is a number: an int when --min, --max, --step and --value are all ints.

A track with a thumb you drag between `--min` and `--max`, in steps of `--step`. The window shows the current value at the right of the track. Use [`gui number`](gui-number.md) to type a number instead, or [`gui progress`](gui-progress.md) to show a fraction nobody can change.

## Usage

```text
gui slider [flags]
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
| `--min` | `number` | Lowest value (default 0). |
| `--max` | `number` | Highest value (default 100). |
| `--step` | `number` | Step between values (default 1). |
| `--value` | `number` | Starting value (default --min). |
| `--on-change` | `closure(any)` | Hook run when the slider is released at a new value. |

## Value

`values.<id>` holds a number. It's an int when every number you give the flags is an int, `--value` included, and a float otherwise:

```nushell
(gui slider --id volume --max 10 --value 7.5 | gui debug).values.volume
# => 7.5
```

A `--value` past either end starts at that end. `--min` has to be less than `--max` and `--step` more than 0, or the command errors.

A hook sets the value by returning `{action: update, values: {<id>: 5.0}}`. The slider keeps it inside the range, and an int slider rounds it. The number has to be a float. An int such as `5`, text, or anything else puts the slider back at its starting value. A hook that sets the value doesn't run `--on-change`.

## Events

While you drag, `values.<id>` and every widget that follows the slider through `--from` update as the thumb moves. The `change` event fires once, when you let go at a new value, and `--on-change` runs then. In the hook, `$s.event` is:

```nushell
{id: volume, kind: change, value: 4}
```

`gui debug` replays a release with `{change: <id>, value: 4}`. It stores the number as given, so keep it inside the range.

## Keys and mouse

- Tab moves the focus to the slider.
- The arrow keys move it one `--step`, Page Up and Page Down ten steps, and Home and End to `--min` and `--max`. Each key fires a `change` event, so `--on-change` runs once per key.
- A click on the track moves the thumb there, and dragging moves it with the pointer.
- `--disabled` draws it greyed out and ignores both.

## Examples

From `help gui slider`:

Show the slider's value as it moves.

```nushell
gui slider --id size --min 8 --max 32 --value 14 | gui label --from size {|n| $'($n)px' } | gui run
```

An int slider's value.

```nushell
(gui slider --id volume --max 10 --value 7 | gui debug).values.volume
```

The label from the help example, after a release at 20:

```nushell
gui slider --id size --min 8 --max 32 --value 14
| gui label --id shown --from size {|n| $'($n)px' }
| gui debug --events [{change: size, value: 20}]
| get values
# => {size: 20, shown: "20px"}
```

A float slider from 0 to 1:

```nushell
(gui slider --id opacity --max 1.0 --step 0.05 --value 0.8 | gui debug).values.opacity
# => 0.8
```

A button that sets the slider to its lowest value:

```nushell
gui slider --id volume --max 10 --value 7
| gui button Mute --id mute {|| {action: update, values: {volume: 0.0}} }
| gui debug --events [{click: mute}]
| get values.volume
# => 0
```

## See also

- [`gui number`](gui-number.md), a number typed or stepped
- [`gui progress`](gui-progress.md), a bar that shows a fraction
- [`gui form`](gui-form.md), which shows `--label` above the slider
- [The state record](../state.md) and [Hooks](../hooks.md)
