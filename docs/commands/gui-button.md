# `gui button`

Add a button that runs a hook when pressed.

A button with a label. Pressing it runs the hook you give after the label, and what the hook returns says what happens next: nothing, new values, a toast, a question, or closing the window. [Hooks](../hooks.md) lists each result. To run a hook from a key or a menu item instead, use [`gui bind`](gui-bind.md) or [`gui menu`](gui-menu.md).

## Usage

```text
gui button <label> [hook] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `label` | `string` | Button text. |
| `hook` | `closure(any)`, optional | Hook run on each press; receives the state record. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--disabled` | switch | Draw the control greyed out and ignore input. |
| `--label` | `string` | Caption shown above the control inside `gui form`. |
| `--variant` | `string` | Look: default, primary, danger, ghost or outline. |
| `--color` | `string` | Tint, in place of --variant: a name (red, green, blue, primary, danger, muted, ...) or '#rrggbb'. |

## Value

A button has no value, so `values` has no entry for it:

```nushell
(gui button Save --id save | gui debug).values
# => {}
```

## Events

A press fires a `click` event and runs the hook. In the hook, `$s.event` is:

```nushell
{id: save, kind: click, value: null}
```

`gui debug` replays a press with `{click: <id>}`. A press also makes the button the state record's `focused` widget. A button without a hook does nothing when pressed.

When the hook asks a question with `{action: confirm, message: ...}`, it runs again once you answer, and `$s.event` is then:

```nushell
{id: del, kind: confirm, value: true, message: "Delete notes.txt?"}
```

`value` is `true` for OK and `false` for Cancel. `gui debug` answers with `{confirm: true}` or `{confirm: false}`.

## Keys and mouse

- Tab moves the focus to the button. Enter or Space then presses it.
- A click presses it.
- `--disabled` draws it greyed out and ignores both.

## Look

`--variant` picks one of the theme's button styles. `--color` tints the button in that color instead, and wins when you pass both. A color name follows the theme; see [Colors](../colors.md). A `--variant` or `--color` that isn't on its list is an error.

## Examples

From `help gui button`:

Save what was typed, then close the window.

```nushell
gui textbox --id name | gui button Save --variant primary {|s| $s.values.name | save -f name.txt; {action: quit} } | gui run
```

A counter.

```nushell
gui label 0 --id count --size h1 | gui button '+1' {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} } | gui run
```

Ask before deleting: the hook runs again with the answer.

```nushell
gui button Delete --variant danger {|s| if $s.event.kind == confirm { if $s.event.value { rm notes.txt } } else { {action: confirm, title: Delete, message: 'Delete notes.txt?'} } } | gui run
```

OK and Cancel buttons, where `action` says which one you pressed:

```nushell
gui textbox --id name
| gui row [(gui button OK --id ok --variant primary {|| {action: submit} }) (gui button Cancel --id cancel {|| {action: quit} })]
| gui debug --events [{change: name, value: Ada} {click: ok}]
| select action values
# => {action: submit, values: {name: Ada}}
```

A toast after a press, which `gui debug` lists under `notices`:

```nushell
gui button Save --id save {|| {action: notify, message: Saved, level: success} }
| gui debug --events [{click: save}]
| get notices
# => [[level, message]; [success, Saved]]
```

The question from the help example, answered with Cancel:

```nushell
gui label '' --id said
| gui button Delete --id del --variant danger {|s|
    if $s.event.kind == confirm {
        {action: update, values: {said: (if $s.event.value { 'deleted' } else { 'kept' })}}
    } else {
        {action: confirm, title: Delete, message: 'Delete notes.txt?'}
    }
}
| gui debug --events [{click: del} {confirm: false}]
| get values.said
# => kept
```

## See also

- [`gui bind`](gui-bind.md) and [`gui menu`](gui-menu.md), which run hooks from keys and menus
- [Hooks](../hooks.md) and [The state record](../state.md)
- [Colors](../colors.md), for `--color`
