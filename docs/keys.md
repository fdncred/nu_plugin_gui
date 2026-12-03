# Keys

## Chords

[`gui bind`](commands/gui-bind.md) and the `key` field of [`gui menu`](commands/gui-menu.md) items take chords such as `cmd-s`, `ctrl+r`, `alt-shift-x`, `f5` or `escape`. Join the parts with `-` or `+`.

- `cmd` is the Command key on macOS, and the Windows or Super key elsewhere.
- `-` and `+` can be the key itself. `cmd--` is Cmd and minus, and `ctrl++` is Ctrl and plus.
- Menus show their keys the way the platform writes them, such as `⌘S` on a Mac.

## Keys the window keeps

| Key | Does |
| --- | --- |
| Esc, Cmd-W, Ctrl-W | Closes the window as its close button does, and `gui run` returns with `action: quit` |
| Cmd-, on macOS, Ctrl-, elsewhere | Opens the [settings](configuration.md#the-settings-dialog) |
| F12, or the key `inspector_key` sets | Opens the [inspector](inspector.md) |

A bind takes any of these first. Esc closes an open dropdown, menu or dialog before it closes the window.

## Keys typed while a hook runs

Keys typed while a hook you started is still running wait for it, then go where it left the focus. Hooks you start are the ones a click, Enter, a bind or a menu item fires. So in `demo ir`, `g150` Enter typed faster than `g`'s hook moves the focus still lands in the go-to box. Esc, Cmd-W and the inspector's key don't wait.

## After selecting text

After you click the text of a hook's panel, a preview or Markdown to select some, the next key goes back to the table, list or field you used before. Cmd-C and Cmd-A, or Ctrl-C and Ctrl-A on Linux and Windows, stay with the text.

## In the terminal

`gui run --term` gets keys from the terminal, which keeps some for itself. See [In the terminal](terminal.md).
