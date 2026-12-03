# The state record

Every hook gets this record, and `gui run` returns it when the window closes. [`gui debug`](commands/gui-debug.md) returns it too, with a few more columns.

| Field | Holds |
| --- | --- |
| `action` | `running` inside a hook, and `submit` or `quit` once the window has closed |
| `event` | Inside a hook, `{id, kind, value}` for what fired it. An answer to `confirm` adds `message` |
| `focused` | The id of the widget used last |
| `selected` | What was submitted, or else the selection of the table, tree, list, select or radio used last |
| `page` | The page of the first tab bar, if there is one |
| `values` | Each widget's value, by id |
| `vars` | What hooks kept with `vars` |
| `panel` | `{title, markdown}` of the docked panel, while one is open |
| `title` | The window title a hook set |

Highlighting the second row and pressing Enter gives:

```nushell
[[name]; [a] [b]]
| gui table --id files
| gui debug --events [{select: files, index: 1} {submit: files}]
| select action focused selected values vars
# => {action: submit, focused: files, selected: {name: b}, values: {files: {index: 1, row: {name: b}, position: 1, shown: 2}}, vars: {}}
```

## Each widget's value

| Widget | Value |
| --- | --- |
| textbox, search | its text |
| checkbox, switch | `true` or `false` |
| slider | a number, an int when `--min`, `--max`, `--step` and `--value` are all ints |
| number | a number, an int when every number given to it is one, or `null` while it's empty |
| date | the day picked, as a date at local midnight, or `null` before one is picked |
| color | `'#rrggbb'`, or `'#rrggbbaa'` when it isn't opaque, or `null` before one is picked |
| radio, select | the chosen item, its index with `--index`, or `null` before one is chosen |
| table, list | `{index, row, position, shown}`, plus `checked` with `--multi` |
| tree | `{path, value}` of the highlighted node |
| label, markdown | the text shown |
| progress | the fill, from 0 to 1 |
| log | the lines |
| tab | `true` while its page shows |

Charts, previews, images, separators and containers have no value.

For a table or list, `index` is the row's place in the data, `position` is its place on screen after sorting and searching, and `shown` is how many rows show.

```nushell
[[name]; [a] [b] [c]] | gui table --id t | gui debug --events [{select: t, index: 1}] | get values.t
# => {index: 1, row: {name: b}, position: 1, shown: 3}
```

## Submitting

These close the window with `action: submit`:

- Enter in a one-line textbox submits its text.
- Enter in a number field submits its number.
- A double-click or Enter on a table or list row submits that row. With `--multi` it submits the ticked rows, or the highlighted row when none are ticked.
- A hook that returns `{action: submit}`.

An `--on-submit` hook replaces what Enter and the double-click would do. Esc, Cmd-W, Ctrl-W and the close button close the window with `action: quit`.

## Ticking rows with --multi

Click a `--multi` box, or press Space on a focused table or list, to tick the highlighted row. Clicking a box gives its table or list the keyboard focus. A double-click on a box ticks and unticks it without submitting.

Ticking a box also highlights its row, so one click runs `--on-select` twice. The first run has `event.kind` set to `check`, and its `event.value` holds the new `checked` and the row that was highlighted before the click.
