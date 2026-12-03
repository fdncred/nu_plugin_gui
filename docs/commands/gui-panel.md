# `gui panel`

Dock Markdown on the right of the window when it opens.

A page of Markdown docked beside the GUI, with a title and a close button along its top. Use it for help, notes or the details of what is highlighted, things people read while they keep working in the window.

It's the same panel a hook opens with `panel` in an update, so hooks can replace its text or close it later. For a page that has to be read and dismissed first, a hook opens a dialog instead. See [Hooks](../hooks.md).

## Usage

```text
gui panel <markdown> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `markdown` | `string` | Markdown to show. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--title` | `string` | Title along the top of the panel. |

## The panel

- The title is bold, with the close button at its right. Below it the Markdown scrolls, and you can select its text.
- The panel is at most 380 pixels wide, and in a narrow window at most 45% of its width. With the [inspector](../inspector.md) open too, the two share 60% of the window.
- Keys still go to the GUI while the panel shows. After you click its text, the next key goes back to the widget you used before. See [Keys](../keys.md).
- A panel isn't a widget. It has no id and no value, and data piped through `gui panel` goes on to the widgets after it.
- A later `gui panel` replaces an earlier one, title and all. A `gui panel` built inside a container's child docks the same way.

## In the state record

Hooks see the panel as `panel` in the state record, `{title, markdown}`, only while it's open. `$s.panel?` is `null` once it's closed. See [The state record](../state.md).

```nushell
gui label hi | gui panel '**h** shows help' --title Keys | gui debug | get panel | to nuon
# => {title: Keys, markdown: "**h** shows help"}
```

- A hook replaces the panel with `{action: update, panel: {title?, markdown}}`. A `title` left out is `null`, not the old title.
- A hook closes it with `panel: null`. Its close button closes it too, and runs no hook.
- A `panel` that isn't a record or `null` shows the error `panel is {title?: string, markdown: string}`, and the panel stays as it was.

## Examples

From `help gui panel`:

Open a window with a panel of help on the right.

```nushell
gui label hi | gui panel '**h** shows help' --title Keys | gui run
```

Hooks see the panel in the state record.

```nushell
(gui label hi | gui panel '**h** shows help' --title Keys | gui debug).panel.title
```

Space hides the panel, and opens it again for the highlighted row:

```nushell
[[n]; [a] [b]]
| gui table --id t
| gui bind space {|s| {action: update, panel: (if $s.panel? == null { {title: Row, markdown: $s.values.t.row.n} })} }
| gui panel a --title Row
| gui debug --events [{key: space} {select: t, index: 1} {key: space}]
| get panel | to nuon
# => {title: Row, markdown: b}
```

A hook that changes the text and keeps the title:

```nushell
gui label hi
| gui panel 'Version 1' --title Notes
| gui bind ctrl-n {|s| {action: update, panel: {title: $s.panel.title, markdown: 'Version 2'}} }
| gui debug --events [{key: ctrl-n}]
| get panel | to nuon
# => {title: Notes, markdown: "Version 2"}
```

A key that closes it:

```nushell
gui label hi
| gui panel 'Press **h** to hide this.' --title Help
| gui bind h {|| {action: update, panel: null} }
| gui debug --events [{key: h}]
| get panel? | to nuon
# => null
```

Data piped in goes past the panel to the table:

```nushell
[[name]; [a] [b]] | gui panel 'Two rows' | gui table --id t | gui debug | get widgets.0.rows
# => 2
```

## See also

- [Hooks](../hooks.md), for the `panel` and `dialog` update fields
- [The state record](../state.md)
- [`gui markdown`](gui-markdown.md), for Markdown inside the layout
- [The inspector](../inspector.md), which docks beside it
