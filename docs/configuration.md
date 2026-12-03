# Configuration

A window's theme, font size and fonts come from three places. The first one that sets a thing wins:

1. `gui run --theme`, `--font-size` and `--no-settings-button`, for one window.
2. What you picked in the settings dialog.
3. `$env.config.plugins.gui`.

## The settings dialog

The button at the right of the status bar opens the window's settings, and so does Cmd-, on macOS or Ctrl-, on Linux and Windows. You can pick:

- the theme: light, dark or system
- the font size
- the text font and the code font, from any installed font
- whether a `--refresh` hook runs
- whether the settings button shows

The shortcut opens the settings when the button is hidden. A window drawn with `--term` gets the button too, since a terminal may not pass the shortcut on.

Everything but the refresh switch is saved in `nu_plugin_gui.json` in Nushell's config directory, which is `$env.XDG_CONFIG_HOME/nushell` when that is set, and every later window starts with it. Picking Default for a font forgets that pick. Delete the file to start over.

## $env.config.plugins.gui

```nushell
$env.config.plugins.gui = {
    theme: system           # light, dark or system
    font_size: 16           # base size in pixels, 6 to 64
    font: 'Inter'           # text font; the theme's own when unset
    mono_font: 'Menlo'      # font of previews and logs; the theme's own when unset
    settings_button: true   # false hides the settings button
    inspector_key: f12      # the key that opens the inspector, as gui bind writes keys
    colors: {               # theme colors in place of the theme's own
        background: '#1e1e2e'
        primary: {background: '#89b4fa'}   # the same as 'primary.background'
        dark: {border: '#45475a'}          # only in the dark theme
        light: {border: '#ccd0da'}         # only in the light theme
    }
}
```

These fill in what you haven't picked in the settings dialog.

## Theme colors

`colors` takes the names gpui-component's theme files use, such as `background`, `foreground`, `border`, `primary.background`, `primary.foreground`, `table.active.background` and `list.active.background`. A nested record spells a dotted name, so `primary: {background: x}` is `'primary.background': x`. Colors under `dark` or `light` apply in that theme only.

A color is `'#rrggbb'`, `'#rrggbbaa'` or a palette name such as `'blue-500'`. A name it doesn't know, or a color it can't read, stops `gui run` with an error that points at it.

## Formats from the shell

Dates and file sizes print in the formats `$env.config.datetime_format` and `$env.config.filesize` set. The rest of the shell's config, such as float precision, stays at Nushell's defaults. See [Limits](limits.md).
