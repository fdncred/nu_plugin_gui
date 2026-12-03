# `gui switch`

Add a toggle switch. Its value is true or false.

A toggle with a label beside it. Its value is `true` while it's on and `false` while it's off, and it starts off unless you pass `--checked`. `--color` colors it while it's on, with a name that follows the theme or `'#rrggbb'`; see [Colors](../colors.md). Use [`gui checkbox`](gui-checkbox.md) for the same value drawn as a box.

## Usage

```text
gui switch <label> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `label` | `string` | Text beside the switch. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--disabled` | switch | Draw the control greyed out and ignore input. |
| `--label` | `string` | Caption shown above the control inside `gui form`. |
| `--checked`, `-c` | switch | Start switched on. |
| `--color` | `string` | Color when on: a name (red, green, blue, primary, danger, muted, ...) or '#rrggbb'. |
| `--on-change` | `closure(any)` | Hook run when the switch is flipped. |

## Value

`values.<id>` holds `true` or `false`:

```nushell
(gui switch 'Dark mode' --id dark --checked | gui debug).values.dark
# => true
```

A hook sets it by returning `{action: update, values: {<id>: true}}`; see [Hooks](../hooks.md). Any value that isn't a bool turns it off. A hook that sets it doesn't run `--on-change`.

## Events

Flipping the switch fires a `change` event, and `--on-change` runs with it. In the hook, `$s.event` is:

```nushell
{id: dark, kind: change, value: true}
```

`gui debug` replays a flip with `{change: <id>, value: true}`.

## Keys and mouse

- Tab moves the focus to the switch. Enter or Space then flips it.
- A click flips it.
- `--disabled` draws it greyed out and ignores both.

## Examples

From `help gui switch`:

Report each flip in a toast.

```nushell
gui switch 'Dark mode' --id dark --on-change {|s| {action: notify, message: $'dark: ($s.values.dark)'} } | gui run
```

The same toast without a window:

```nushell
gui switch 'Dark mode' --id dark --on-change {|s| {action: notify, message: $'dark: ($s.values.dark)'} }
| gui debug --events [{change: dark, value: true}]
| get notices
# => [[level, message]; [info, "dark: true"]]
```

A switch that changes the window's theme:

```nushell
gui switch 'Dark mode' --id dark --on-change {|s| {action: update, theme: (if $s.values.dark { 'dark' } else { 'light' })} }
| gui debug --events [{change: dark, value: true}]
| get theme
# => dark
```

A button that turns a switch and a checkbox off:

```nushell
gui switch Wrap --id wrap
| gui checkbox Hidden --id hidden --checked
| gui button Reset --id reset {|| {action: update, values: {wrap: false, hidden: false}} }
| gui debug --events [{change: wrap, value: true} {click: reset}]
| get values
# => {wrap: false, hidden: false}
```

## See also

- [`gui checkbox`](gui-checkbox.md), the same value as a box
- [Colors](../colors.md), for `--color`
- [The state record](../state.md) and [Hooks](../hooks.md)
