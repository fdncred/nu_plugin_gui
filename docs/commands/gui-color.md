# `gui color`

Add a color picker: a field that opens a palette, sliders and a hex field.

A field that shows a color. A click on it opens a popup with a palette, sliders and a hex field, and each change there sets the value. The value is the color as hex text, which a hook can pass on to anything that takes `'#rrggbb'`.

## Usage

```text
gui color [flags]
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
| `--value` | `string` | Starting color: '#rrggbb', '#rrggbbaa' or '#rgb'. |
| `--on-change` | `closure(any)` | Hook run when a color is picked. |

## Value

`values.<id>` holds the color as lowercase `'#rrggbb'`, or `'#rrggbbaa'` when it isn't opaque, and `null` before you pick one. `--value` takes `'#rgb'`, `'#rrggbb'` or `'#rrggbbaa'` in any case, and reads back in that one spelling. An alpha of `ff` drops off:

```nushell
(gui color --id c --value '#1E66F5FF' | gui debug).values.c
# => #1e66f5
```

A color name such as `red`, hex without its `#`, or empty text is an error in `--value`. This field takes no names, unlike `--color` on other widgets.

A hook sets the color by returning `{action: update, values: {<id>: '#22c55e'}}`, with any text `--value` takes. `null` or `''` clears it. Anything else, a name included, leaves the color as it was and shows a warning toast. A hook that sets the color doesn't run `--on-change`.

## Events

Picking a color fires a `change` event, and `--on-change` runs with it. In the hook, `$s.event` is:

```nushell
{id: accent, kind: change, value: "#22c55e"}
```

`gui debug` replays a pick with `{change: <id>, value: '#22C55E'}`, and spells the color as the window would.

## Keys and mouse

- A click on the field opens the popup. Only a click opens it.
- In the popup, a click on the palette or a drag of a slider changes the color, and so does hex typed in its field. Each change fires a `change` event.
- `--disabled` draws a dimmed field that takes no focus and opens no popup.

## Examples

From `help gui color`:

Ask for a color.

```nushell
gui form [(gui color --id accent --value '#1e66f5' --label Accent)] | gui run | get values.accent
```

Colors read back as lowercase #rrggbb.

```nushell
(gui color --id c --value '#ABC' | gui debug).values.c
```

A label that follows the color through `--from`:

```nushell
gui color --id accent --value '#1e66f5'
| gui label --id hex --from accent {|c| $'accent is ($c)' }
| gui debug --events [{change: accent, value: '#ABC'}]
| get values.hex
# => accent is #aabbcc
```

A button that sets the color from a hook:

```nushell
gui color --id accent --value '#1e66f5'
| gui button Green --id green {|| {action: update, values: {accent: '#22C55E'}} }
| gui debug --events [{click: green}]
| get values.accent
# => #22c55e
```

A color name from a hook keeps the old color and warns:

```nushell
gui color --id accent --value '#1e66f5'
| gui button Red --id red {|| {action: update, values: {accent: red}} }
| gui debug --events [{click: red}]
| select values notices
# => {values: {accent: "#1e66f5"}, notices: [[level, message]; [warning, "update: accent: use '#rrggbb', '#rrggbbaa' or '#rgb'"]]}
```

## See also

- [`gui form`](gui-form.md), which shows `--label` above the field
- [`gui date`](gui-date.md), the other picker
- [Colors](../colors.md), for the `--color` names other widgets take
- [The state record](../state.md) and [Hooks](../hooks.md)
