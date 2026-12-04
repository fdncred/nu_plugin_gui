# `gui preview`

Add a text view that follows the highlighted row of a table, tree or list.

A pane of text that changes as you move through a [`gui table`](gui-table.md), [`gui tree`](gui-tree.md) or [`gui list`](gui-list.md). When the highlighted row names a file, the preview shows the start of that file with its syntax colored. A folder shows its listing, and any other row shows as text. With a closure, it shows whatever the closure returns for the row. Put it beside the table in a [`gui split`](gui-split.md) for a file browser.

For Markdown you build yourself, use [`gui markdown`](gui-markdown.md). For lines that keep arriving, use [`gui log`](gui-log.md).

## Usage

```text
gui preview [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `source` | `closure(any)`, optional | Closure that turns the highlighted row into text. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--from` | `string` | Id of the table, tree or list to follow. |
| `--data` | `any` | Text, or a row naming a file, to show instead of following anything. Hooks can replace it. |
| `--max-bytes` | `int` | How much of a file to read (default 64 KiB). |
| `--line-numbers`, `-n` | switch | Number the lines. Long lines then scroll instead of wrapping. |

## Data

A preview shows the first of these it has:

1. The current value of its `--from` widget: a table's highlighted row, a tree's highlighted node, a list's highlighted item, or another widget's value, such as a textbox's text.
2. Its own data: `--data`, or data piped into the subexpression that built it.
3. Without either, the highlighted row of the first table, tree or list in the window, even when you use a later one.
4. With no table, tree or list in the window, the pipeline's data.

[Data](../data.md) has the general rules. A stream piped into a preview is read whole, as one value.

Without a closure, the preview turns that value into text:

- A string that names a file, or a record whose `path` or `name` column names one, shows the file's first `--max-bytes` bytes. `path` is tried before `name`. A relative name is under the shell's current directory.
- A file with a zero byte in what was read shows as `binary file, 98820 bytes`, with the file's full size.
- A folder shows its entries sorted by name, with a `/` after each folder.
- Anything else shows as text. A record shows as `key: value` lines, a list as one item per line, and a string as it is, so a name that isn't a file shows the row's fields.
- No highlighted row shows nothing.

With a closure, the preview runs it on that value and shows what it returns, with the same rules for records and lists. It reads no file, so a closure that returns a file name shows the name. The closure runs again each time the highlight moves. While it runs, the old text stays, dimmed, or `loading…` shows when there's none yet. If it fails, the preview shows its error.

## Value

A preview has no entry in `values`. `gui debug` shows its text in the `text` column of its row in `widgets`.

A hook sets what it shows with `{action: update, values: {<id>: <text>}}`. From then on the preview keeps that value and stops following the table, until a hook sets another. A value that names a file shows the file, as a row would.

A hook scrolls the preview with `{action: update, scroll: {<id>: <line>}}`, counted from 1. With `--line-numbers` the line goes to the middle of the pane, and without it to the top. See [Hooks](../hooks.md).

## Events

A preview fires no events and takes no hooks.

## Keys and mouse

- The wheel or trackpad scrolls the text. With `--line-numbers`, a long line makes the pane scroll sideways.
- After you click the text, the next key goes back to the table, list or field you used before, so the arrows keep moving through the rows. Cmd-C and Cmd-A, or Ctrl-C and Ctrl-A on Linux and Windows, stay with the text. See [Keys](../keys.md).

## Colors

A file's text is colored by its syntax, with bat's grammars and a theme that matches the window. Nushell files, `.nu` and `.nuon`, are colored by the shell's own `nu-highlight`, which uses your `color_config`. A Markdown file, `.md` or `.markdown`, shows rendered as Markdown instead of as text. Colors are made in the background, so a large file never holds up the window. Meanwhile the preview keeps what it showed before, and the new text appears once the lines in view are colored. If that takes longer than a tenth of a second, the text appears plain and its colors follow.

Text that holds ANSI escapes, as `nu-highlight`, `ansi` and `bat --color=always` write them, draws in those colors. A closure's text, and text a hook sets, keep only the colors of their escapes. See [Colors](../colors.md).

## Examples

From `help gui preview`:

A file browser with a preview pane.

```nushell
ls | gui split [(gui table --columns [name size]) (gui preview)] | gui run
```

Source files with numbered lines.

```nushell
ls *.rs | gui split [(gui table --columns [name size]) (gui preview --line-numbers)] | gui run
```

Show each keybinding's event beside the list, colored as Nushell code.

```nushell
$env.config.keybindings | gui split [(gui table --columns [name modifier keycode]) (gui preview {|row| $row.event | to nuon --indent 2 | nu-highlight })] | gui run
```

A row that names no file shows its fields:

```nushell
[[name event]; [ctrl-r history]]
| gui split [(gui table --id t) (gui preview --id p)]
| gui debug
| get widgets.0.children.1.text
| lines
# => ["name: ctrl-r", "event: history"]
```

A folder shows its listing:

```nushell
[[name]; [docs/screenshots]]
| gui split [(gui table --id t) (gui preview --id p)]
| gui debug
| get widgets.0.children.1.text
| lines
| first 3
# => ["discord-gui.png", "disk.png", "files.png"]
```

A closure picks what to show for the highlighted row:

```nushell
[[name event]; [a one] [b two]]
| gui split [(gui table --id t) (gui preview --id p {|row| $row.event })]
| gui debug --events [{select: t, index: 1}]
| get widgets.0.children.1.text
# => "two"
```

A preview that shows the file named in a textbox, cut to its first 26 bytes:

```nushell
gui textbox --id file
| gui preview --id p --from file --max-bytes 26
| gui debug --events [{change: file, value: examples/tour.nu}]
| get widgets.1.text
# => "# `demo tour`. Load it wit"
```

A key that jumps the preview to line 40 of the highlighted file:

```nushell
ls examples | gui split [(gui table --columns [name]) (gui preview --id p --line-numbers)] | gui bind ctrl-g {|| {action: update, scroll: {p: 40}} } | gui run
```

## See also

- [`gui table`](gui-table.md), [`gui tree`](gui-tree.md) and [`gui list`](gui-list.md), which a preview follows
- [`gui markdown`](gui-markdown.md), for Markdown text
- [`gui split`](gui-split.md), which puts the preview beside its table
- [Data](../data.md), [Hooks](../hooks.md) and [Colors](../colors.md)
