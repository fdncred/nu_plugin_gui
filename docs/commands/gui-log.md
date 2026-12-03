# `gui log`

Add a scrolling log view: one line per item, newest at the bottom.

A pane of lines in the code font, one per item of its data, with the newest at the bottom. Pipe a stream into it, such as a command's output, and the lines show as they arrive, with the view moving to the end each time. A hook can also add lines on a `gui run --refresh` timer or when a button is pressed.

For one block of text that you replace as a whole, use [`gui preview`](gui-preview.md) or [`gui label`](gui-label.md).

## Usage

```text
gui log [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `source` | `closure(any)`, optional | Closure that turns the --from value or the data into lines. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--max-lines` | `int` | Keep only the newest lines (default 10000). |

## Data

A log shows its `--from` widget's current value, its `--data`, data piped into its own subexpression, or the pipeline's data, the first of these it has, by the rules in [Data](../data.md). A source closure gets that value and returns the lines.

- Each item of a list is one line. A string shows as it is, and any other value shows on one line as a table cell would, so a record shows as `{record 2 fields}`. Turn records into text first, with a closure or before the pipe.
- Command output arrives a line at a time. A string piped in whole is one item, even when it holds newlines.
- A lone record becomes one `{column, value}` record per field, and those show as `{record 2 fields}` too.
- `null` or no data shows no lines.

A builder doesn't read a stream piped into it. It keeps it and returns at once, so `^tail -f app.log | gui log` builds without waiting, and the window adds each line as the command prints it. See [Data](../data.md) for how long a stream is read and how many rows it keeps.

## Value

`values.<id>` is the list of items the log shows, as they are, so strings stay strings and records stay records. It holds only the newest `--max-lines` of them.

```nushell
1..5 | each { $'line ($in)' } | gui log --id log --max-lines 2 | gui debug | get values.log
# => ["line 4", "line 5"]
```

A hook replaces every line with `{action: update, values: {<id>: [...lines]}}`. To add a line, return the old lines with it appended. A single value instead of a list becomes one line. `--max-lines` applies to what a hook sets too. The hook's lines become the log's own data, so it stops following its `--from` widget or the pipeline's data. See [Hooks](../hooks.md).

## Events

A log fires no events and takes no hooks.

## Keys and mouse

- The wheel or trackpad scrolls the lines.
- When new lines arrive, from a stream or a hook, the log moves to the last line.

## Searching

[`gui search`](gui-search.md) hides the lines that don't match. `values.<id>` still holds every line.

## Colors

Lines draw in the window's code font. ANSI escapes in a line, as `ansi` and `bat --color=always` write them, draw as colors. See [Colors](../colors.md).

## Examples

From `help gui log`:

Follow a file: each line shows as tail prints it.

```nushell
^tail -f app.log | gui log | gui run
```

A clock that logs a line a second.

```nushell
gui log --id log | gui run --refresh 1sec {|s| {action: update, values: {log: ($s.values.log? | default [] | append (date now | format date '%T'))}} }
```

Three ticks of a refresh hook that appends a line each time:

```nushell
gui log --id log
| gui debug {|s| {action: update, values: {log: ($s.values.log | append tick)}} } --events [{refresh: true} {refresh: true} {refresh: true}]
| get values.log
# => [tick, tick, tick]
```

A closure that turns records into lines:

```nushell
[[level msg]; [info started] [warn 'disk low']]
| gui log --id log {|rows| $rows | each {|r| $'($r.level): ($r.msg)' } }
| gui debug
| get values.log
# => ["info: started", "warn: disk low"]
```

A button that adds a line with the time it was pressed:

```nushell
gui button Mark {|s| {action: update, values: {log: ($s.values.log | append (date now | format date '%T'))}} }
| gui log --id log
| gui run
```

Command output, a line at a time:

```nushell
^printf 'one\ntwo\n' | gui log --id log | gui debug | get values.log
# => [one, two]
```

## See also

- [`gui preview`](gui-preview.md), for one block of text
- [`gui search`](gui-search.md), which filters the lines
- [`gui run`](gui-run.md), whose `--refresh` hook can add lines
- [Data](../data.md) and [Hooks](../hooks.md)
