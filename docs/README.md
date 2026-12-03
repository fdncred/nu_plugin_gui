# nu_plugin_gui docs

The `gui` commands build desktop windows out of Nushell pipelines. Start with [Building a GUI](building.md), then look up commands below.

## Topics

| Page | Covers |
| --- | --- |
| [Building a GUI](building.md) | Builders, containers, ids, sizes and the flags every builder takes |
| [Data](data.md) | Where a widget's data comes from, closures, and streams |
| [Hooks](hooks.md) | What buttons, binds, menus and `--on-*` closures return, and how they run |
| [The state record](state.md) | What hooks get and `gui run` returns, each widget's value, and submitting |
| [Colors](colors.md) | `--color`, file colors, `color_config`, syntax colors and ANSI escapes |
| [Keys](keys.md) | Chords, the keys the window keeps, and keys typed while a hook runs |
| [Configuration](configuration.md) | The settings dialog, `$env.config.plugins.gui` and theme colors |
| [Inspector](inspector.md) | F12's view of any widget, and the event log |
| [In the terminal](terminal.md) | `gui run --term` with kitty graphics or sixel |
| [Limits](limits.md) | What the plugin doesn't do, and where it has run |

## Commands

| Running | |
| --- | --- |
| [`gui`](commands/gui.md) | Help for the family |
| [`gui run`](commands/gui-run.md) | Opens the window and waits until it closes |
| [`gui debug`](commands/gui-debug.md) | Runs the GUI with no window and replays events |

| Layout | |
| --- | --- |
| [`gui row`](commands/gui-row.md) | Children side by side |
| [`gui column`](commands/gui-column.md) | Children top to bottom, scrolling with `--scroll` |
| [`gui split`](commands/gui-split.md) | Panes you resize by dragging |
| [`gui tab`](commands/gui-tab.md) | A page of a tab bar |
| [`gui box`](commands/gui-box.md) | A titled, outlined group |
| [`gui form`](commands/gui-form.md) | Inputs as labelled rows |
| [`gui separator`](commands/gui-separator.md) | A dividing line with an optional caption |
| [`gui panel`](commands/gui-panel.md) | Markdown docked on the right when the window opens |

| Text and data | |
| --- | --- |
| [`gui label`](commands/gui-label.md) | Text, the window title or the status bar |
| [`gui markdown`](commands/gui-markdown.md) | Rendered Markdown |
| [`gui table`](commands/gui-table.md) | A table with sortable columns and a highlighted row |
| [`gui tree`](commands/gui-tree.md) | Nested data, or a directory with `--walk` |
| [`gui list`](commands/gui-list.md) | Items to pick one or several from |
| [`gui log`](commands/gui-log.md) | Lines of text, newest at the bottom |
| [`gui preview`](commands/gui-preview.md) | The file or value behind the highlighted row |
| [`gui chart`](commands/gui-chart.md) | A bar, line, area or pie chart |
| [`gui image`](commands/gui-image.md) | An image file |
| [`gui progress`](commands/gui-progress.md) | A progress bar |

| Inputs | |
| --- | --- |
| [`gui button`](commands/gui-button.md) | A button that runs a hook |
| [`gui textbox`](commands/gui-textbox.md) | A text field, one line or several |
| [`gui number`](commands/gui-number.md) | A number field with `-` and `+` buttons |
| [`gui slider`](commands/gui-slider.md) | A slider |
| [`gui checkbox`](commands/gui-checkbox.md) | A checkbox |
| [`gui switch`](commands/gui-switch.md) | A toggle switch |
| [`gui radio`](commands/gui-radio.md) | Radio buttons |
| [`gui select`](commands/gui-select.md) | A dropdown with a search box |
| [`gui date`](commands/gui-date.md) | A date field that opens a calendar |
| [`gui color`](commands/gui-color.md) | A color field that opens a palette |
| [`gui search`](commands/gui-search.md) | A box that filters tables, trees, lists and logs |

| Keys and menus | |
| --- | --- |
| [`gui bind`](commands/gui-bind.md) | A key chord that runs a hook |
| [`gui menu`](commands/gui-menu.md) | A menu bar whose items run hooks |

Each command page lists its parameters and flags as `help` shows them, then what the widget's value is, the events it fires, its keys, and examples checked with `gui debug`.
