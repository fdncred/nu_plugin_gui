# `gui debug`

Run a composed GUI without opening a window: replay events and return the resulting state.

Runs a GUI with no window. It replays a list of events, runs the hooks and closures they fire exactly as `gui run` would, and returns the [state record](../state.md) plus what each widget shows. Tests and scripts use it to check a GUI without a display.

## Usage

```text
gui debug [hook] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `record` |
| `gui` | `record` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `hook` | `closure(any)`, optional | The `gui run` refresh hook, run by {refresh: true} events. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--events`, `-e` | `list<any>` | Events to replay, in order. |

## Result

The result is the record `gui run` would return, with `action: running` while no event has closed the window, plus these columns:

| Column | Holds |
| --- | --- |
| `widgets` | Each top-level widget with what it shows, such as a table's `rows` and `visible` counts, a label's `text`, an `error` from its closure, and a container's `children` |
| `theme` | The theme a hook switched to, or `null` |
| `notices` | The toasts hooks asked for, as `{level, message}` |
| `dialogs` | The dialogs hooks opened |
| `question` | The `{title, message}` of a `confirm` that's waiting for an answer, or `null` |
| `closed` | Whether a hook or an event closed the window |
| `live` | Whether a piped stream was still going when the events started |

```nushell
[[name size]; [a 1] [b 2]]
| gui table --id t
| gui button Save --id save {|s| {action: notify, message: $'saved ($s.values.t.row.name)'} }
| gui debug --events [{select: t, index: 1} {click: save}]
# => {action: running, focused: save, selected: {name: b, size: 2},
# =>  values: {t: {index: 1, row: {name: b, size: 2}, position: 1, shown: 2}}, vars: {},
# =>  widgets: [{id: t, kind: table, rows: 2, visible: 2}, {id: save, kind: button}],
# =>  theme: null, notices: [[level, message]; [info, "saved b"]], dialogs: [], question: null,
# =>  closed: false, live: false}
```

## Events

`--events` takes a list of records, replayed in order. Each names its widget by id, and an id no widget has is an error.

| Event | Does |
| --- | --- |
| `{click: id}` | Presses a button |
| `{change: id, value: v}` | Sets an input's value as typing, ticking or dragging would, and runs its `--on-change`. `set` is the same |
| `{submit: id}` | Presses Enter on a textbox, number field, table, tree or list |
| `{select: id, index: n}` | Highlights row or item `n` of a table, list, select or radio. `index: null` clears it |
| `{select: id, path: 'a.b'}` | Highlights a tree node by its path |
| `{check: id, index: n, on?: bool}` | Ticks row `n` of a `--multi` table or list, or unticks it with `on: false` |
| `{sort: id, column: c, descending?: bool}` | Sorts a table by a column. `column: null` unsorts it |
| `{page: id, index: n}` | Shows page `n` of the tab bar that tab `id` is in |
| `{focus: id}` | Moves the keyboard focus |
| `{key: chord}` | Presses a key chord, such as `'cmd-s'`, for `gui bind` and menu keys |
| `{menu: id, path: [File Save]}` | Picks a menu item by its names or indexes |
| `{refresh: true}` | Runs the `hook` closure, as a `gui run --refresh` tick would |
| `{confirm: bool}` | Answers the question a `confirm` hook asked, `true` for OK. A `confirm` event with no question waiting is an error |
| `{close: true}` | Closes the window, as Esc would |

Events after the window closes are ignored.

## Streams

Piped streams are read until they end, for up to 5 seconds, before the first event. Each keeps its newest 100,000 rows, as in `gui run`. `live` is `true` when a stream was still going after the 5 seconds.

## Examples

From `help gui debug`:

Type into a textbox.

```nushell
(gui textbox --id name | gui debug --events [{change: name, value: nu}]).values.name
```

Press a button whose hook submits.

```nushell
(gui button Go {|| {action: submit, selected: 42} } | gui debug --events [{click: button-0}]).selected
```

See what each widget shows.

```nushell
ls | gui split [(gui table) (gui preview)] | gui debug | get widgets.0.children
```

Answer a hook's question with Cancel:

```nushell
gui button Delete --id del {|s|
    if $s.event.kind == confirm {
        {action: notify, message: $'answer: ($s.event.value)'}
    } else {
        {action: confirm, message: 'Delete it?'}
    }
}
| gui debug --events [{click: del} {confirm: false}]
| select question notices
# => {question: null, notices: [[level, message]; [info, "answer: false"]]}
```

Check a refresh hook:

```nushell
gui label 0 --id n | gui debug {|s| {action: update, values: {n: 1}} } --events [{refresh: true}] | get values.n
# => 1
```

## See also

- [`gui run`](gui-run.md), the same GUI in a window
- [Hooks](../hooks.md) and [The state record](../state.md)
- `examples/test-demos.nu`, which checks the demos with `gui debug`
