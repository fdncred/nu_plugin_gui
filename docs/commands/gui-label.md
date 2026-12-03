# `gui label`

Add text: inline, as the window title (--titlebar), or in the status bar (--status).

A line of text. It shows the text you give it, or text it works out from data, from another widget through `--from`, or from a closure. `--titlebar` makes the text the window title instead, and `--status` puts it in the status bar along the bottom. Use [`gui markdown`](gui-markdown.md) for headings, lists and code.

A label is also where a hook shows a result. Give it an `--id`, and a button or a key can set its text.

## Usage

```text
gui label [text] [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `text` | `oneof<string, closure(any)>`, optional | The text to show, or a closure that computes it. |
| `source` | `closure(any)`, optional | Closure that turns the --from value or the data into the text. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--titlebar` | switch | Use the text as the window title. |
| `--status` | switch | Show the text in the status bar along the bottom. |
| `--size`, `-s` | `string` | Text size: small, medium, large, h3, h2 or h1. |
| `--bold`, `-b` | switch | Bold text. |
| `--muted`, `-m` | switch | Dimmed text. |
| `--color` | `string` | Text color: a name (red, green, blue, primary, danger, muted, ...) or '#rrggbb'. |

## Value

`values.<id>` holds the text the label shows, as a string.

```nushell
(gui label 'Hello from nushell' --id greeting | gui debug).values.greeting
# => Hello from nushell
```

A hook sets the text with `{action: update, values: {<id>: 'new text'}}`; see [Hooks](../hooks.md). A number shows as its text, so `3.5` shows `3.5`. A record or a list leaves the label empty.

Once a hook sets the text, the label keeps it. It stops following its `--from` widget, so a later change there doesn't show:

```nushell
gui textbox --id name
| gui label --id l --from name {|n| $'Hello, ($n)' }
| gui bind ctrl-l {|| {action: update, values: {l: Fixed}} }
| gui debug --events [{change: name, value: Ada} {key: ctrl-l} {change: name, value: Bob}]
| get values.l
# => Fixed
```

A label takes no keys. `--focus` on one only sets `focused` in the state record.

## Where the text comes from

- The text argument shows as you give it.
- Without a text argument, the label shows the current value of its `--from` widget, else its `--data`, else the data piped in. With both flags, `--from` wins. [Data](../data.md) says more about where data comes from. A list shows one item a line, and a record one `key: value` a line.
- A closure, given first or after the text, gets that value and returns the text. With no data at all it gets `null`.
- `--data`, `--from` and a closure each take the place of the text argument, so `gui label hi --data there` shows `there`. Piped data doesn't, so `'piped' | gui label hi` shows `hi`.
- When the closure fails, the label shows its error message.
- ANSI escapes in the text keep their colors. See [Colors](../colors.md).
- A `--from` that names no widget stops `gui run` and `gui debug` with the error `Unknown widget in --from`.

## Title bar and status bar

`--titlebar` takes the label out of the layout. Its text becomes the window title, and hooks see it as `title` in the state record. `gui run --title` wins over it, and of two `--titlebar` labels the first one wins.

Only a fixed text argument sets the title. A `--titlebar` label that gets its text from a closure, `--data`, `--from` or piped data leaves the window with no title from it:

```nushell
gui textbox --id name
| gui label --titlebar --from name {|n| $'Editing ($n)' }
| gui debug --events [{change: name, value: notes.txt}]
| get title? | to nuon
# => null
```

Setting the label's value from a hook changes `values.<id>` but not the title. Return `title` in the update to retitle the window:

```nushell
gui label First --titlebar --id t
| gui bind ctrl-t {|| {action: update, values: {t: Second}} }
| gui debug --events [{key: ctrl-t}]
| select title values | to nuon
# => {title: First, values: {t: Second}}
```

`--status` puts the text in the status bar along the bottom of the window, smaller and dimmed. Several `--status` labels sit side by side in the order you built them, with the settings button at the right of the same bar. A status label's text follows `--from`, closures and hooks the same way an inline label's does.

Given both flags, `--titlebar` wins. `--size`, `--bold`, `--muted` and `--color` only style a label drawn in the layout.

## Style

- The sizes are `small`, `medium`, `large`, `h3`, `h2` and `h1`. `medium` is the window's font size and the default. The others keep their ratio to it. With a font size of 14 they are 12, 14, 17, 20, 24 and 30 pixels. Change the font size in the [settings](../configuration.md).
- `sm`, `md` and `lg` also work, in any case. Any other name is an error that lists the sizes.
- `h1`, `h2` and `h3` are semibold. `--bold` makes any size bold.
- `--muted` draws the text in the theme's dimmed color. `--color` sets the color and wins over `--muted`. [Colors](../colors.md) lists the names.
- In a column, a label keeps its own width and sits at the left. See [`gui column`](gui-column.md).

## Examples

From `help gui label`:

A window with a heading.

```nushell
gui label 'Hello from nushell' --size h1 | gui run
```

Greet whatever is typed, as it is typed.

```nushell
gui textbox --id name | gui label --from name {|n| $'Hello, ($n)!' } | gui run
```

A table with the current directory in the status bar.

```nushell
ls | gui table | gui label --status $'(pwd)' | gui run
```

A label that describes the highlighted row of a table:

```nushell
[[name size]; [a.txt 10] [b.txt 20]]
| gui table --id files
| gui label --id info --from files {|row| $'($row.name) is ($row.size) bytes' }
| gui debug --events [{select: files, index: 1}]
| get values.info
# => b.txt is 20 bytes
```

A record shows one field a line:

```nushell
{name: Ada, role: admin} | gui label --id who | gui debug | get values.who | lines | to nuon
# => ["name: Ada", "role: admin"]
```

A counter that a button adds to:

```nushell
gui label 0 --id count --size h1
| gui button '+1' {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} }
| gui debug --events [{click: button-0} {click: button-0}]
| get values.count
# => 2
```

A window titled from a textbox when you press Enter in it:

```nushell
gui label Untitled --titlebar
| gui textbox --id name --on-submit {|s| {action: update, title: $s.values.name} }
| gui debug --events [{change: name, value: notes.txt} {submit: name}]
| get title
# => notes.txt
```

## See also

- [`gui markdown`](gui-markdown.md), for formatted text
- [`gui run`](gui-run.md), whose `--title` wins over `--titlebar`
- [Data](../data.md), [Hooks](../hooks.md) and [The state record](../state.md)
- [Colors](../colors.md)
