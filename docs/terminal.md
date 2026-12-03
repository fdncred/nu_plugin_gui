# In the terminal

`gui run --term` draws the GUI inside the terminal, and the terminal's mouse and keys drive it. It returns the same record a window would.

```nushell
ls | gui table | gui run --term | get selected.name
```

## What the terminal needs

The terminal has to show kitty graphics, as kitty, Ghostty, WezTerm, iTerm2 and Rex do, or sixel images. If it shows neither, or there's no GPU to draw with, `gui run --term` opens a normal window instead. The Windows 10 console answers as one that shows neither, so `--term` should open a window there. That hasn't been tried.

Inside tmux the GUI draws sixel, since tmux doesn't pass kitty graphics on. tmux has to be built with sixel, and the terminal outside it has to show sixel.

## How it differs from a window

- The GUI fills the terminal and resizes with it, so `--size` doesn't apply.
- With the `system` theme, the GUI goes dark or light to match the terminal's background, if the terminal reports it.
- A terminal that reports the mouse in pixels, such as Rex or WezTerm, gets exact clicks. Other terminals report a cell, and the click lands in its middle.
- Cmd chords reach the GUI only from a terminal with the kitty keyboard protocol, such as Rex, kitty or Ghostty, and only the chords the terminal doesn't keep for itself. Bind Ctrl chords for anything that has to work everywhere.
- The settings button is there as in a window. Use it when the terminal doesn't pass Cmd-, or Ctrl-, on.
- A hook that prints draws over the GUI.

Where the terminal allows it, as kitty, Ghostty and Rex do, only the part of a frame that changed is sent.

The [inspector](inspector.md) works the same in the terminal.
