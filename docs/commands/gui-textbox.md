# `gui textbox`

Add a text field, single-line or multi-line (--rows).

A text field. Without `--rows` it holds one line, and Enter in it submits the window, so `gui textbox | gui run | get selected` is a prompt. With `--rows` it's a box that many lines tall, and Enter starts a new line. Use [`gui number`](gui-number.md) for a number and [`gui search`](gui-search.md) for a box that filters tables and lists.

## Usage

```text
gui textbox [flags]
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
| `--placeholder` | `string` | Hint shown while empty. |
| `--value` | `string` | Initial text. |
| `--password` | switch | Hide the text as it is typed. |
| `--rows` | `int` | Make a multi-line box this many rows tall. |
| `--on-change` | `closure(any)` | Hook run after each edit. |
| `--on-submit` | `closure(any)` | Hook run when Enter is pressed (single-line only). |

## Value

`values.<id>` holds the text. It starts as `--value`, or `''` without it. `--password` hides the text on screen, and the value is still the plain text:

```nushell
gui textbox --id pw --password | gui debug --events [{change: pw, value: hunter2}] | get values.pw
# => hunter2
```

A hook sets the text by returning `{action: update, values: {<id>: 'new text'}}`. A number or a date becomes its text. A value with no text form, such as a record or `null`, empties the box. A hook that sets the text doesn't run `--on-change`.

## Events

Each edit fires a `change` event, and `--on-change` runs with it. In the hook, `$s.event` is:

```nushell
{id: name, kind: change, value: Ada}
```

`gui debug` replays an edit with `{change: <id>, value: 'Ada'}`, which sets the whole text.

Enter in a one-line box fires a `submit` event with the same value, which `gui debug` replays with `{submit: <id>}`:

```nushell
{id: name, kind: submit, value: Ada}
```

## Keys and mouse

- Tab or a click moves the focus into the box.
- Enter submits a one-line box, as the next section says, and starts a new line in a `--rows` box.
- Esc closes the window, since a textbox has nothing of its own for Esc to close. See [Keys](../keys.md).
- `--password` adds a button at the end of the box that shows or hides the text.
- `--disabled` draws it greyed out and takes no typing.

## Submitting

Enter in a one-line box without `--on-submit` closes the window. `gui run` then returns `action: submit` with the text as `selected`:

```nushell
gui textbox --id name | gui debug --events [{change: name, value: Ada} {submit: name}] | select action selected
# => {action: submit, selected: Ada}
```

With `--on-submit`, Enter runs that hook instead, and the window stays open until a hook closes it. In a `--rows` box, Enter adds a line and does neither. See [The state record](../state.md) for how each widget submits.

## Examples

From `help gui textbox`:

Ask for a line of text.

```nushell
gui textbox --placeholder 'Your name' | gui run | get selected
```

The textbox's value is its text.

```nushell
(gui textbox --id name --value nu | gui debug).values.name
```

A greeting that follows the box through `--from`:

```nushell
gui textbox --id name --placeholder 'Your name'
| gui label --id hi --from name {|n| $'Hello, ($n)!' }
| gui debug --events [{change: name, value: Ada}]
| get values
# => {name: Ada, hi: "Hello, Ada!"}
```

A chat line, where Enter adds the text to a log and empties the box:

```nushell
gui log --id said
| gui textbox --id msg --on-submit {|s| {action: update, values: {said: ($s.values.said | append $s.event.value), msg: ''}} }
| gui debug --events [{change: msg, value: hello} {submit: msg} {change: msg, value: again} {submit: msg}]
| get values
# => {said: [hello, again], msg: ""}
```

A `--rows` box keeps the newlines in its text:

```nushell
gui textbox --id notes --rows 4 | gui debug --events [{change: notes, value: "one\ntwo"}] | get values.notes | lines
# => [one, two]
```

## See also

- [`gui number`](gui-number.md) and [`gui search`](gui-search.md), the other fields you type in
- [`gui form`](gui-form.md), which shows `--label` above the box
- [The state record](../state.md) and [Hooks](../hooks.md)
