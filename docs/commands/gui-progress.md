# `gui progress`

Add a progress bar.

A bar that fills from left to right. `--label` puts a caption at its left, and the fill shows as a whole percent at its right. Use it to show how far a job has got.

A hook moves the bar, often the [`gui run --refresh`](gui-run.md) hook, or a closure works the fill out from another widget's value.

## Usage

```text
gui progress [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `source` | `closure(any)`, optional | Closure that turns the --from value into a number. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--color` | `string` | Bar color: a name (red, green, blue, primary, danger, muted, ...) or '#rrggbb'. |
| `--value` | `number` | Starting value. |
| `--total` | `number` | The value of a full bar. |
| `--label` | `string` | Text beside the bar. |

## Value

`values.<id>` holds the fill, a float from 0 to 1. That's not the number you gave the bar:

```nushell
(gui progress --id p --value 5 --total 10 | gui debug).values.p
# => 0.5
```

- The bar shows `--value` out of `--total`. `--total` is 1 unless you give it, so without it `--value` is the fill itself.
- Without `--value` the bar starts empty.
- The fill stays between 0 and 1. `--value 20 --total 10` reads as `1.0`, and `--value -3` as `0.0`.
- `--total` has to be above zero. `--total 0` is an error.

A hook sets the number out of `--total`, not the fill. With `--total 10`, setting `7.5` reads back as `0.75`, so a hook that steps the bar multiplies the fill it reads by the total, as the help example does. See [Hooks](../hooks.md).

```nushell
gui progress --id p --total 10
| gui bind ctrl-p {|| {action: update, values: {p: 7.5}} }
| gui debug --events [{key: ctrl-p}]
| get values.p
# => 0.75
```

The bar reads a float, and only `--value` takes an int. A hook that sets an int such as `5`, text, or anything else that isn't a float empties the bar, so write `5.0`. An int or text from `--data`, the pipeline, `--from` or a closure doesn't count at all. The bar keeps its `--value`, or stays empty without one, so end such a closure with `into float`.

```nushell
gui progress --id p --total 10
| gui bind ctrl-p {|| {action: update, values: {p: 5}} }
| gui debug --events [{key: ctrl-p}]
| get values.p
# => 0.0
```

## Where the number comes from

- `--value` sets where the bar starts.
- A float from `--data`, the pipeline or the `--from` widget takes the place of `--value`. With both `--from` and `--data`, `--from` wins. Without a closure, the `--from` widget's value has to be a float already, such as a slider's with float bounds.
- A closure gets the `--from` value, or the data, and returns the number.
- A number a hook sets lasts until the `--from` widget changes. Then the closure's number takes over again:

```nushell
gui slider --id s --min 0 --max 100 --value 40
| gui progress --id p --from s {|v| $v / 100 }
| gui bind ctrl-p {|| {action: update, values: {p: 0.1}} }
| gui debug --events [{key: ctrl-p} {change: s, value: 60}]
| get values.p
# => 0.6
```

[Data](../data.md) says more about where a widget's data comes from.

## Look

- The bar takes the width the caption leaves. The window rounds the percent at its right to a whole number.
- `--color` colors the filled part. [Colors](../colors.md) lists the names.
- In a column the bar stretches across the column's width.
- The bar fires no events and takes no keys. `--focus` on it only sets `focused` in the state record.

## Examples

From `help gui progress`:

A bar that fills over ten seconds.

```nushell
gui progress --value 0 --total 10 --id p | gui run --refresh 1sec {|s| {action: update, values: {p: (($s.values.p * 10) + 1)}} }
```

The same bar after three ticks, without a window:

```nushell
gui progress --value 0 --total 10 --id p
| gui debug --events [{refresh: true} {refresh: true} {refresh: true}] {|s| {action: update, values: {p: (($s.values.p * 10) + 1)}} }
| get values.p
# => 0.3
```

A bar that follows a slider through a closure:

```nushell
gui slider --id volume --min 0 --max 100 --value 40
| gui progress --id level --from volume {|v| $v / 100 }
| gui debug --events [{change: volume, value: 80}]
| get values | to nuon
# => {volume: 80, level: 0.8}
```

A captioned bar three steps of four along:

```nushell
gui progress --id copied --label Copying --total 4 --value 3 | gui debug | get values.copied
# => 0.75
```

## See also

- [`gui run`](gui-run.md), whose `--refresh` hook runs on a timer
- [`gui slider`](gui-slider.md), a bar you drag
- [Hooks](../hooks.md) and [The state record](../state.md)
- [Colors](../colors.md)
