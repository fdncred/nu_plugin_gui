# `gui menu`

Add a menu bar with dropdown menus whose items run hooks.

A row of entries along the top of the window, above every other widget. An entry with items opens a dropdown, and items can open submenus. Each item runs a hook when you pick it, and an item's `key` shows beside it and works while the window is open. The window draws the bar itself on every platform, so on macOS it isn't in the menu bar at the top of the screen.

Use a menu for commands people look for by name. For a shortcut with nothing to show, use [`gui bind`](gui-bind.md).

## Usage

```text
gui menu <items> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `items` | `list<any>` | Menu bar entries: {name, items?, action?, key?} records. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |

## Events

Picking an item fires a `menu` event, and its `action` runs with it. In the hook, `$s.event` holds the menu's id and the item's name:

```nushell
{id: m, kind: menu, value: Open}
```

Pressing an item's `key` fires a `key` event instead, as a bind does:

```nushell
{id: '', kind: key, value: ctrl-o}
```

`gui debug` replays a pick with `{menu: <id>, path: [File Open]}`. The path goes from the bar down, by names or by indexes, and the indexes count `'-'` lines. A name or index that isn't there is an error. Replay a key with `{key: ctrl-o}`.

## Keys and mouse

- Click an entry in the bar to open its dropdown.
- In an open dropdown, Up and Down move between items, Enter picks one, Right opens a submenu and Left closes it.
- Esc closes an open dropdown before it closes the window.
- An item's key runs it without opening the menu.

## Menu items

Each entry, in the bar or in a dropdown, is a record with these fields:

| Field | Holds |
| --- | --- |
| `name` | The text. Every entry needs one |
| `items` | A list of entries. In the bar it makes a dropdown, and inside a dropdown a submenu. Submenus nest as deep as you like |
| `action` | The hook the entry runs when you pick it |
| `key` | A chord, written as [Keys](../keys.md) says. In a dropdown it shows at the right of the item, the way the platform writes it. It runs the item while the window is open |

- The string `'-'` inside `items` draws a line between two items. Any other string is an item with that name and no action.
- An entry in the bar with no `items` runs its `action` as soon as you click it.
- An item with no `action` does nothing when you pick it.
- A [`gui bind`](gui-bind.md) of the same chord wins over an item's `key`. Of two items with the same key, the first one built wins.
- An entry without a `name`, `items` that isn't a list, an `action` that isn't a closure, or an entry that is neither a record nor a string stops the command with an error.

Every `gui menu` adds its entries to the same bar, in the order you built them. A menu built inside a container's child goes in the bar too. A menu takes no room in the layout and has no value, so `--width`, `--height` and `--focus` do nothing in the window. `--id` names it for `gui debug` and for the events its items fire.

## Examples

From `help gui menu`:

A File menu with Reload and Quit.

```nushell
ls | gui menu [{name: File, items: [{name: Reload, key: cmd-r, action: {|| ls }} '-' {name: Quit, key: cmd-q, action: {|| {action: quit} }}]}] | gui table | gui run
```

Pick a menu item without a window.

```nushell
(gui menu [{name: File, items: [{name: Quit, action: {|| {action: quit} }}]}] | gui debug --events [{menu: menu-0, path: [File Quit]}]).action
```

What an item's hook gets in `$s.event`:

```nushell
gui menu --id m [{name: File, items: [{name: Open, action: {|s| {action: update, vars: {event: $s.event}} }}]}]
| gui debug --events [{menu: m, path: [File Open]}]
| get vars.event | to nuon
# => {id: m, kind: menu, value: Open}
```

A submenu, picked by name:

```nushell
gui label hi --id l
| gui menu [{name: File, items: [
    {name: Recent, items: [{name: notes.txt, action: {|s| {action: update, values: {l: $s.event.value}} }}]}
    '-'
    {name: Quit, action: {|| {action: quit} }}
]}]
| gui debug --events [{menu: menu-0, path: [File Recent notes.txt]}]
| get values.l
# => notes.txt
```

The same kind of path by index, where the `'-'` line is index 1:

```nushell
gui menu [{name: File, items: [{name: Open} '-' {name: Quit, action: {|| {action: quit} }}]}]
| gui debug --events [{menu: menu-0, path: [0 2]}]
| get action
# => quit
```

An entry in the bar that runs at once, with no dropdown:

```nushell
gui label hi --id l
| gui menu [{name: Reload, action: {|| {action: update, values: {l: reloaded}} }}]
| gui debug --events [{menu: menu-0, path: [Reload]}]
| get values.l
# => reloaded
```

A bind of the same key wins over the menu item:

```nushell
gui label hi --id l
| gui menu [{name: File, items: [{name: Save, key: cmd-s, action: {|| {action: update, values: {l: menu}} }}]}]
| gui bind cmd-s {|| {action: update, values: {l: bind}} }
| gui debug --events [{key: cmd-s}]
| get values.l
# => bind
```

## See also

- [`gui bind`](gui-bind.md), for keys without a menu item
- [Keys](../keys.md), for how to write chords
- [Hooks](../hooks.md) and [The state record](../state.md)
- [`gui debug`](gui-debug.md)
