# `gui checkbox`

Add a checkbox. Its value is true or false.

A box with a label beside it. Its value is `true` while it's ticked and `false` while it isn't, and it starts unticked unless you pass `--checked`. Use [`gui switch`](gui-switch.md) for the same value drawn as a toggle.

## Usage

```text
gui checkbox <label> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `label` | `string` | Text beside the box. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--disabled` | switch | Draw the control greyed out and ignore input. |
| `--label` | `string` | Caption shown above the control inside `gui form`. |
| `--checked`, `-c` | switch | Start checked. |
| `--on-change` | `closure(any)` | Hook run when the box is toggled. |

## Value

`values.<id>` holds `true` or `false`. A hook sets it by returning `{action: update, values: {<id>: true}}`; see [Hooks](../hooks.md).

```nushell
(gui checkbox Hidden --id hidden --checked | gui debug).values.hidden
# => true
```

## Events

Ticking or unticking the box fires a `change` event, and `--on-change` runs with it. In the hook, `$s.event` is:

```nushell
{id: hidden, kind: change, value: true}
```

`gui debug` replays a tick with `{change: <id>, value: true}`.

## Keys and mouse

- Tab moves the focus to the box. Enter or Space then ticks or unticks it.
- A click ticks or unticks it without moving the focus, so the keys keep going to the widget you used before.
- `--disabled` draws it greyed out and ignores both.

## In a form

Inside [`gui form`](gui-form.md) the box shows its own label beside it. The form draws no `--label` caption above a checkbox, so the flag has no effect.

## Examples

From `help gui checkbox`:

Ask a yes/no question.

```nushell
gui checkbox 'Include hidden files' --id hidden | gui button OK {|| {action: submit} } | gui run | get values.hidden
```

The value of a checked box.

```nushell
(gui checkbox Hidden --id hidden --checked | gui debug).values.hidden
```

A label that follows the box through `--from`:

```nushell
gui checkbox 'Show hidden files' --id hidden
| gui label --id note --from hidden {|on| if $on { 'hidden files shown' } else { 'hidden files left out' } }
| gui debug --events [{change: hidden, value: true}]
| get values
# => {hidden: true, note: "hidden files shown"}
```

A button that flips the box from a hook:

```nushell
gui checkbox Hidden --id hidden
| gui button Flip --id flip {|s| {action: update, values: {hidden: (not $s.values.hidden)}} }
| gui debug --events [{click: flip}]
| get values.hidden
# => true
```

## See also

- [`gui switch`](gui-switch.md), the same value as a toggle
- [`gui form`](gui-form.md), which lays inputs out in rows
- [The state record](../state.md) and [Hooks](../hooks.md)
