# Hooks

A hook is a closure the window runs when something happens. These all take one:

- [`gui button`](commands/gui-button.md), when it's pressed
- `--on-change` on inputs, `--on-select` on tables, trees and lists, and `--on-submit` on tables, lists, textboxes and number fields. A tree's `--on-submit` runs only from a `gui debug` event, since the window sends a tree no submit
- [`gui bind`](commands/gui-bind.md), for a key chord
- [`gui menu`](commands/gui-menu.md) items
- `gui run --refresh`, on a timer

The hook gets the [state record](state.md) as `$in`, and as its first parameter if it declares one. Inside a hook, `$s.event` says what fired it.

```nushell
gui label 0 --id count --size h1
| gui button '+1' {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} }
| gui run
```

## What a hook returns

| Hook returns | Effect |
| --- | --- |
| nothing | No change |
| `{action: submit, selected?: any}` | Closes the window. `gui run` returns that `selected`, or the current selection |
| `{action: quit}` | Closes the window |
| `{action: update, values?: {id: value}, data?: any, title?: string, theme?: light\|dark\|system}` | Sets widget values, replaces the pipeline's data, retitles the window and switches the theme. It can also carry the fields in the next table |
| `{action: notify, message: string, level?: info\|success\|warning\|error}` | Shows a toast. It can carry every field `update` takes |
| `{action: confirm, message: string, title?: string}` | Asks OK or Cancel, then runs the same hook again with the answer |
| anything else | Replaces the pipeline's data, so every widget that shows it redraws |

## Update fields

| Field | Effect |
| --- | --- |
| `select: {id: index}` | Highlights that row of a table or list, or that item of a select or radio, and scrolls it into view. The index is the row's place in the data, wherever a sort or search shows it. `null` clears a table's or list's highlight. The widget's `--on-select` hook runs as if you had picked the row |
| `select: {id: {position: n}}` | Picks the row shown at place `n` instead, or the last one when `n` is past the end. `{position: ($s.values.t.position + 1)}` steps down a sorted table |
| `scroll: {id: line}` | Scrolls a preview so that line, counted from 1, is in the middle, or at the top when the preview wraps lines (no `--line-numbers`) |
| `focus: id` | Moves the keyboard focus to that widget |
| `dialog: {title?: string, markdown: string}` | Opens a dialog that shows the Markdown. Esc or its close button shuts it |
| `panel: {title?: string, markdown: string}` | Docks the Markdown on the right of the window, or replaces what the panel shows. Keys still go to the GUI, so a hook can keep it up to date. `null` or the panel's close button closes it. [`gui panel`](commands/gui-panel.md) opens the window with one |
| `vars: {name: value}` | Keeps values for later hooks, which find them in the state record's `vars`. Names you don't give keep their values |

## Values a hook can set

Through `values`, each widget takes:

| Widget | Takes |
| --- | --- |
| textbox, search, label | new text |
| checkbox, switch | a bool |
| number | a number, or its text such as `'8'` |
| slider, progress | a float such as `50.0`. An int puts a slider back to its starting value and empties a progress bar |
| date | a date or `'YYYY-MM-DD'` |
| color | `'#rrggbb'` |
| radio, select, list | the item or its index |
| tab | `true`, which shows its page |
| table, tree, log, chart, preview | new data |

## Asking OK or Cancel

A hook that returns `confirm` runs again once you answer. That time its event is `{id, kind: confirm, value: bool, message}`. `value` is true for OK and false for Cancel or Esc, `id` is the widget whose event asked, and `message` is the question, so one hook can ask more than one:

```nushell
gui button Delete {|s|
    if $s.event.kind == confirm {
        if $s.event.value { rm notes.txt; {action: notify, message: 'Deleted'} }
    } else {
        {action: confirm, title: Delete, message: 'Delete notes.txt?'}
    }
} | gui run
```

## How hooks run

Hooks run one at a time, in the order they fired. Each one gets the state as it is when it starts, so it sees what the hooks before it did, even when keys come faster than hooks finish. See [Keys](keys.md) for keys typed while a hook runs.

A hook that fails shows its error in a red toast, and the window stays open.

Some hooks put a "Working…" popup over the window when they run longer than 0.3 seconds: one started by a click, Enter, a double-click, a key bind, a menu item or a check box. The popup also keeps clicks from queueing more hooks behind it. Hooks that run as you type, drag a slider or move through rows, and `--refresh` hooks, run without it.

## Trying hooks without a window

[`gui debug`](commands/gui-debug.md) replays events, runs the hooks they fire, and returns the state, so you can check a hook from a script:

```nushell
gui label 0 --id count
| gui button '+1' --id plus {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} }
| gui debug --events [{click: plus} {click: plus}]
| get values.count
| into int
# => 2
```
