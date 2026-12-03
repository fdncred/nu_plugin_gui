# `gui search`

Add a search box that filters tables, trees, lists and logs as you type.

A text box that filters other widgets as you type. A row stays when one of its cells contains the text, and the other rows hide. Without `--for`, a search filters every [table](gui-table.md), [tree](gui-tree.md), [list](gui-list.md) and [log](gui-log.md) in the window. `--for` names the ones it filters. Hidden rows stay in each widget's data.

## Usage

```text
gui search [flags]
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
| `--placeholder` | `string` | Hint shown while empty. |
| `--case-sensitive`, `-s` | switch | Respect case when matching. |
| `--columns` | `list<string>` | Match only these record columns. |
| `--for` | `list<string>` | Ids of the widgets to filter. |
| `--on-change` | `closure(any)` | Hook run after each edit. |

## Value

`values.<id>` holds the text, `''` at the start. An empty search shows every row.

A hook sets the text by returning `{action: update, values: {<id>: 'text'}}`, and the widgets it filters redraw. A hook that sets the text doesn't run `--on-change`.

## Events

Each edit fires a `change` event, and `--on-change` runs with it. In the hook, `$s.event` is:

```nushell
{id: q, kind: change, value: an}
```

`gui debug` replays an edit with `{change: <id>, value: 'an'}`, which sets the whole text. Enter in a search box does nothing.

## Keys and mouse

- Tab or a click moves the focus into the box.
- Without `--placeholder`, the empty box shows `Search`.
- A button at the end of the box clears it once it holds text.
- Esc closes the window. See [Keys](../keys.md).

## Matching

- A row stays when any of its cells contains the text. An item that isn't a record, such as a line of a log, has to contain it itself.
- A cell matches by the text it shows, so the ANSI codes in a colored cell never match.
- Two searches over one widget combine, and a row has to match both.
- When typing hides the highlighted row of a table or list, the first row that still shows takes the highlight, and that widget's `--on-select` hook runs.
- [`gui tree`](gui-tree.md) says how a search filters a tree.
- An id in `--for` that no widget has is an error.

## Examples

From `help gui search`:

A filterable file list.

```nushell
ls | gui search --placeholder 'filter files' | gui table | gui run
```

A search that hides `apple`, so `banana` takes the highlight:

```nushell
[[name]; [apple] [banana] [cherry]]
| gui search --id q
| gui table --id t
| gui debug --events [{change: q, value: an}]
| get values.t
# => {index: 1, row: {name: banana}, position: 0, shown: 1}
```

A search that filters one table of two:

```nushell
[[name]; [apple] [banana] [cherry]]
| gui search --id q --for [left]
| gui row [(gui table --id left) (gui table --id right)]
| gui debug --events [{change: q, value: an}]
| get values
| {left: $in.left.shown, right: $in.right.shown}
# => {left: 1, right: 3}
```

A search that looks only in the `note` column:

```nushell
[[name note]; [apple red] [banana yellow] [cherry red]]
| gui search --id q --columns [note]
| gui table --id t
| gui debug --events [{change: q, value: red}]
| get values.t.shown
# => 2
```

A search over the lines of a log, where `visible` counts the lines that still show:

```nushell
['error: disk' 'info: ok' 'error: net']
| gui search --id q
| gui log --id l
| gui debug --events [{change: q, value: error}]
| get widgets.1.visible
# => 2
```

## See also

- [`gui table`](gui-table.md), [`gui tree`](gui-tree.md), [`gui list`](gui-list.md) and [`gui log`](gui-log.md), the widgets a search filters
- [`gui textbox`](gui-textbox.md), a text field that filters nothing
- [The state record](../state.md) and [Hooks](../hooks.md)
