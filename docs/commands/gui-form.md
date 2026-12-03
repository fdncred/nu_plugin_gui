# `gui form`

Lay inputs out as labelled form rows, using each child's --label.

A form stacks its inputs top to bottom and puts each one's `--label` above it as a caption. Use it for a set of fields people fill in. Each field carries its own caption, so you don't need a [`gui label`](gui-label.md) for each one.

Build each child in its own subexpression, as [Building a GUI](../building.md) shows.

## Usage

```text
gui form <children> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `children` | `list<any>` | Inputs, each with --label. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |

## Layout

- The children stack top to bottom, each under its caption, and the controls stretch across the form's width.
- A form never stretches. It is as tall as what's in it, so put a table or another widget that stretches outside the form.
- A child's own `--width` and `--height` don't apply inside a form.

A form has no value and fires no events. Each input keeps its own value, by its own id. Enter in a one-line textbox submits the window with its text, as it does outside a form; see [The state record](../state.md). `--focus` belongs on an input inside the form. On the form itself it only sets `focused` in the state record.

## Labels

The form shows the `--label` of these inputs, above the control:

- [`gui textbox`](gui-textbox.md)
- [`gui select`](gui-select.md) and [`gui radio`](gui-radio.md)
- [`gui slider`](gui-slider.md) and [`gui number`](gui-number.md)
- [`gui date`](gui-date.md) and [`gui color`](gui-color.md)

A checkbox, switch or button takes `--label` too, but the form doesn't show it. The text beside the box, on the switch or in the button is its caption.

A child without a `--label` gets no caption. That way a row of buttons, a label or any other widget can sit in a form too.

## Examples

From `help gui form`:

A sign-in form.

```nushell
gui form [(gui textbox --id name --label Name) (gui textbox --id pass --label Password --password) (gui select [admin user] --id role --label Role)] | gui button 'Sign in' --variant primary {|| {action: submit} } | gui run | get values
```

The same form without a window, with a name typed and the second role picked:

```nushell
gui form [
    (gui textbox --id name --label Name)
    (gui textbox --id pass --label Password --password)
    (gui select [admin user] --id role --label Role)
]
| gui debug --events [{change: name, value: Ada} {select: role, index: 1}]
| get values | to nuon
# => {name: Ada, pass: "", role: user}
```

Enter in a field submits the window with that field's text:

```nushell
gui form [(gui textbox --id name --label Name) (gui textbox --id email --label Email)]
| gui debug --events [{change: name, value: Ada} {submit: name}]
| select action selected | to nuon
# => {action: submit, selected: Ada}
```

Other inputs in a form. The checkbox shows its own text and no caption:

```nushell
gui form [
    (gui slider --id volume --label Volume --min 0 --max 100 --value 60)
    (gui number --id copies --label Copies --value 1)
    (gui radio [small medium large] --id fit --label Fit --horizontal --selected 1)
    (gui checkbox 'Send a copy to me' --id copy)
]
| gui debug
| get values | to nuon
# => {volume: 60, copies: 1, fit: medium, copy: false}
```

## See also

- [Building a GUI](../building.md), for `--label` and the other flags inputs take
- [`gui box`](gui-box.md) and [`gui column`](gui-column.md)
- [The state record](../state.md), for each input's value and submitting
