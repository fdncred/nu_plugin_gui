# Inspector

The inspector shows what the window knows about any widget, and logs the events and hooks as they happen. F12 docks it at the right of the window, and F12 again closes it.

On a Mac keyboard, hold fn for F12 unless the function keys are set to work as standard keys. `inspector_key` in [`$env.config.plugins.gui`](configuration.md) sets another key.

With a hook's panel open too, the panel and the inspector share 60% of a narrow window, so the GUI keeps the rest.

## The widget under the pointer

While the inspector is open, the pointer is a crosshair over the GUI, and the widget under it gets a blue outline. The top of the inspector shows:

- The widget: its id, its command, the containers it's in, every option its builder took, where its data comes from, how many rows it shows, its value as hooks see it in `values`, its selection, the widgets that follow it with `--from`, its hooks, and the GPUI control that draws it with that control's own state.
- The pointer: its position in the window and in the widget, the widget's bounds, the keys held, and the last key and click. The last key is named the way `gui bind` takes it.
- The window: its title, size and scale, theme, fonts, `--refresh`, the focused widget, the running hooks and the bound keys.

The first line names what the pointer is on inside the widget: a table's row and cell, such as `row 16 (position 16), column name: row 17`, a list's item, or a menu bar's entry. Over an open dropdown, menu or dialog it says the pointer is there, not on the widget drawn below. A widget scrolled out of a `--scroll` column isn't found where it would be.

Alt-click a widget to pin the inspector to it, so the pointer can cross other widgets on the way to the inspector. Alt-click it again to let go.

## The event log

The bottom of the inspector logs the events, the hooks and closures they started, what each returned, and how long it took. It shows the widget's entries, or every entry with its widget.

- Entries are numbered from when the window opened, oldest at the top.
- The log keeps the last 200 entries from the moment the window opens, so it shows what led up to opening the inspector. A first number other than 1 means older entries have dropped off.
- It scrolls on its own and stays on the newest entry unless you scroll up, so the inspector never grows with it.

Drag the line between the two parts to give either one more room.

## While it's open

The GUI keeps working, so you can click and type and watch the events arrive. A `--password` textbox's text shows as `(hidden)`. The inspector works the same under `gui run --term`.
