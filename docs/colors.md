# Colors

The window draws data in the colors Nushell gives it in the terminal, and a few widgets take a color of their own.

## --color

[`gui label`](commands/gui-label.md), [`gui button`](commands/gui-button.md), [`gui progress`](commands/gui-progress.md), [`gui switch`](commands/gui-switch.md) and [`gui chart`](commands/gui-chart.md) take `--color`. It's a name or `'#rrggbb'`.

The names are red, green, blue, yellow, magenta, cyan, primary, danger, success, warning, info, muted, foreground, white and black. They follow the theme, so `primary` is the theme's primary color in light and dark.

A button's color tints it in place of `--variant`. A chart's color fills its bars, line or area.

```nushell
gui label 'Saved' --color success | gui progress --data 0.3 --color warning | gui run
```

## Data colors

- File names take their colors from `LS_COLORS`, or Nushell's own defaults when it isn't set, as `ls` colors them. That covers the columns that pipeline metadata marks as paths in rows piped straight in (`ls` marks `name`), a `name` column beside a `type` column, list items that show one of those, and every node of `gui tree --walk`. Rows from `--data`, an items list, `--from`, a source closure or a hook have no metadata, so only the rule for `name` beside `type` colors them. [`gui table --paths`](commands/gui-table.md) names path columns for rows without metadata. `$env.config.ls.use_ls_colors = false` turns file colors off.
- Values take their colors by type from `$env.config.color_config`, as `table` draws them. That covers table cells, list items, the values in a data tree's `key: value` labels, and table headers through `header`. An entry that is a closure runs once for each distinct value, in the background. The value shows plain until its color comes back, then keeps it.
- Files in a [preview](commands/gui-preview.md) take colors by their syntax, from bat's grammars, with a theme that matches the window. Nushell files (`.nu`, `.nuon`) go through the shell's own `nu-highlight`.
- ANSI escapes keep their colors in a preview, label, log, status line or table cell, so `nu-highlight`, `ansi` and `bat --color=always` work. A colored cell is searched and sorted by the text it shows. Its escapes win over its type's color where they set one.
- Code blocks in [`gui markdown`](commands/gui-markdown.md) take colors by their fence's language.

```nushell
ls examples | gui split [(gui table --columns [name size]) (gui preview --line-numbers)] | gui run
ps | gui split [(gui table --columns [pid name]) (gui preview {|p| $p | to nuon --indent 2 | nu-highlight })] | gui run
```

![demo regex in the light theme: capture groups lit in their own colors beside a table of the matches](screenshots/regex.png)

## Contrast

The terminal's red, green, yellow, blue, magenta and cyan come from the window's theme. Any other color with less than 3:1 contrast against what it's drawn on gets darker or lighter until it stands out, keeping its hue. `LS_COLORS` and `color_config` are usually picked for a dark terminal, and this keeps them readable in the light theme.

## Theme colors

`colors` in `$env.config.plugins.gui` replaces the theme's own colors. See [Configuration](configuration.md#theme-colors).
