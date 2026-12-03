# `gui markdown`

Add a scrollable view of rendered Markdown.

A page of Markdown drawn with headings, lists, tables, code blocks and links, which you can scroll and select text from. Give it the Markdown as an argument, pipe it in, or let a closure build it from another widget's value. `open README.md | gui markdown` shows the file as it was written.

For a file that changes with the highlighted row of a table, a [`gui preview`](gui-preview.md) shows a Markdown file rendered too. For a single line of plain text, use [`gui label`](gui-label.md).

## Usage

```text
gui markdown [text] [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `text` | `oneof<string, closure(any)>`, optional | Markdown source, or a closure that computes it. |
| `source` | `closure(any)`, optional | Closure that turns the --from value or the data into Markdown. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |

## Data

Without a closure, the view shows the first of these it has:

1. The current value of its `--from` widget, its `--data`, or data piped into the subexpression that built it.
2. The `text` argument.
3. The pipeline's data.

So the `text` argument loses to `--from`, `--data` and data piped into its own subexpression, and wins over the pipeline's data.

With a closure, the view shows what the closure returns for the `--from` value, or else for the data, and ignores the `text` argument. A closure given as the first argument is that closure. [Data](../data.md) has the general rules.

What the view makes of the value:

- A string is the Markdown source. A stream piped in, such as `open --raw notes.md`, is read whole.
- Rows from `from md`, which `open` gives for a `.md` file, show as the Markdown they came from. When the rows came straight from `open`, the view reads the lines they cover back from the file, so the page looks as written. Rows you kept with `where` show only their lines, with a blank line where others were left out.
- `from md` rows without their file, such as `$text | from md`, are put back together from the rows. Headings, lists, code, links, images, rules and tables survive, but emphasis and block quotes are lost, since the rows don't record them. [Limits](../limits.md) has more.
- A record shows as `key: value` lines, and a list as one item per line.
- `null` or no data shows an empty page.

## Value

`values.<id>` is the Markdown source the view shows, as a string.

```nushell
gui markdown '# Hello' --id page | gui debug | get values.page
# => "# Hello"
```

A hook replaces the page with `{action: update, values: {<id>: <text>}}`. The view then keeps that text, even when its `--from` widget changes later, until a hook sets other text. See [Hooks](../hooks.md).

## Events

A Markdown view fires no events and takes no hooks.

## Keys and mouse

- The wheel or trackpad scrolls the page.
- Drag over the text to select it, and copy it with Cmd-C, or Ctrl-C on Linux and Windows.
- After you click the text, the next key other than copy or select all goes back to the table, list or field you used before. See [Keys](../keys.md).

## Colors

Code blocks are colored by the language their fence names, such as `nu` or `rust`. The rest takes the window's theme. See [Colors](../colors.md).

## Examples

From `help gui markdown`:

Read a README.

```nushell
open README.md | gui markdown | gui run
```

Show only a README's code blocks.

```nushell
open README.md | where element == code | gui markdown | gui run
```

Pick a Markdown file and read it beside the list.

```nushell
glob *.md | gui split [(gui table) (gui markdown --from table-0 {|f| open --raw $f })] | gui run
```

A live Markdown editor, where the page on the right follows what you type on the left:

```nushell
gui split [(gui textbox --id src --rows 20) (gui markdown --id page --from src)]
| gui debug --events [{change: src, value: '# Hi'}]
| get values.page
# => "# Hi"
```

A table turned into a Markdown table by a closure:

```nushell
[[name size]; [a 1] [b 2]] | gui markdown --id page {|rows| $rows | to md } | gui debug | get values.page | lines
# => ["| name | size |", "| --- | --- |", "| a | 1 |", "| b | 2 |"]
```

`from md` rows without their file lose emphasis and block quotes:

```nushell
"# Notes\n\nSome *emphasis*.\n\n> a quote" | from md | gui markdown --id page | gui debug | get values.page | lines
# => ["# Notes", "", "Some emphasis.", "", "a quote"]
```

A button that turns the page:

```nushell
gui markdown 'Press the button' --id page
| gui button Next {|| {action: update, values: {page: '# Page 2'}} }
| gui debug --events [{click: button-0}]
| get values.page
# => "# Page 2"
```

## See also

- [`gui preview`](gui-preview.md), which renders a `.md` file the highlighted row names
- [`gui label`](gui-label.md), for plain text
- [`gui panel`](gui-panel.md), for Markdown docked at the side of the window
- [Data](../data.md), [Hooks](../hooks.md) and [Limits](../limits.md)
