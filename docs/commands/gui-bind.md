# `gui bind`

Bind a key chord to a hook while the window is open.

A bind runs a hook when you press a key chord anywhere in the window. It isn't a widget, so it has no id and no value, and it adds nothing to the layout. Use it for shortcuts that don't belong to one widget, such as reloading data, moving a table's highlight or switching tabs.

For a shortcut that people can also find by name, give a [`gui menu`](gui-menu.md) item a `key` instead.

## Usage

```text
gui bind <key> <hook>
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `key` | `string` | The chord, e.g. cmd-s or ctrl+r. |
| `hook` | `closure(any)` | Hook to run; receives the state record. |

## Events

Pressing the chord runs the hook with a `key` event. In the hook, `$s.event` is:

```nushell
{id: '', kind: key, value: ctrl-shift-x}
```

The id is empty, since no widget fires the event. The value is the chord in one spelling: lowercase, joined with `-`, with the modifiers in alphabetical order. `esc` becomes `escape`, `return` becomes `enter`, `option` becomes `alt`, `control` becomes `ctrl`, and `command` becomes `cmd`. `focused` in the state record stays on the widget you used last.

The hook returns what any hook returns. See [Hooks](../hooks.md), and [Keys](../keys.md) for keys you type while a hook still runs.

`gui debug` replays a press with `{key: <chord>}`, spelled any way. It runs binds and menu keys only. The window's own keys don't run there, so `{key: escape}` with no bind leaves the window open. Replay closing the window with `{close: true}`.

## Chords

[Keys](../keys.md) says how to write a chord. Case, `-` or `+`, and the order of the modifiers don't matter, so `Shift+Ctrl+X` and `ctrl-shift-x` are the same chord.

- An empty chord is an error.
- Of two binds of the same chord, the later one wins.
- A bind wins over a menu item's `key` for the same chord.
- A bind takes Esc, Cmd-W, the settings key and the inspector key before the window does. `gui bind escape` stops Esc from closing the window.
- A focused text field keeps the keys it types, such as plain letters. A bind of `j` doesn't run while you type in a textbox.
- A bind built inside a container's child works across the whole window.
- In `gui run --term`, the terminal keeps some chords for itself. See [In the terminal](../terminal.md).

## Examples

From `help gui bind`:

Reload the table with ctrl-r.

```nushell
ls | gui table | gui bind ctrl-r {|| ls } | gui run
```

Escape closes the window.

```nushell
(gui label hi | gui bind escape {|| {action: quit} } | gui debug --events [{key: esc}]).action
```

What the hook gets in `$s.event`, kept in `vars` so `gui debug` shows it:

```nushell
gui label hi
| gui bind Shift+Ctrl+X {|s| {action: update, vars: {event: $s.event}} }
| gui debug --events [{key: ctrl-shift-x}]
| get vars.event | to nuon
# => {id: "", kind: key, value: ctrl-shift-x}
```

A hook that returns plain data replaces the pipeline data, so the table reloads:

```nushell
[[name]; [a]]
| gui table --id t
| gui bind ctrl-r {|| [[name]; [x] [y]] }
| gui debug --events [{key: Ctrl+R}]
| get widgets.0.rows
# => 2
```

j and k move a table's highlight down and up:

```nushell
[[n]; [a] [b] [c]]
| gui table --id t
| gui bind j {|s| {action: update, select: {t: {position: ($s.values.t.position + 1)}}} }
| gui bind k {|s| {action: update, select: {t: {position: ([($s.values.t.position - 1) 0] | math max)}}} }
| gui debug --events [{key: j} {key: j} {key: k}]
| get values.t.row.n
# => b
```

The later of two binds of one chord wins:

```nushell
gui label hi --id l
| gui bind ctrl-r {|| {action: update, values: {l: first}} }
| gui bind ctrl-r {|| {action: update, values: {l: second}} }
| gui debug --events [{key: ctrl-r}]
| get values.l
# => second
```

Without a bind, `{key: escape}` does nothing in `gui debug`, and `{close: true}` closes the window:

```nushell
gui label hi | gui debug --events [{key: escape}] | get action
# => running
gui label hi | gui debug --events [{close: true}] | get action
# => quit
```

## See also

- [Keys](../keys.md), for how to write chords and the keys the window keeps
- [`gui menu`](gui-menu.md), whose items can carry a key
- [Hooks](../hooks.md) and [The state record](../state.md)
- [`gui debug`](gui-debug.md)
