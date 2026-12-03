# Data

Tables, trees, lists, logs, charts, previews, labels, markdown, images, progress bars, selects and radio groups show data. This page says where each one gets it, how closures change it, and how streams arrive.

## Where a widget's data comes from

A widget that shows data uses the first of these it has:

1. The current value of its `--from` widget, passed through its closure if it has one. For a table, tree, list or select, that value is the highlighted row or item.
2. Its own `--data`, or else data piped into the subexpression that built it, as in `gui split [(ls | gui table) (ps | gui table)]`.
3. Data piped into a container it's in, as in `gui row [(ps | gui column [(gui table) (gui chart)])]`.
4. The pipeline's data, which is whatever was piped into the first builder.

A label, markdown or image given its text or path as an argument shows that, unless it has `--from`, `--data`, or data piped into its own subexpression inside a container. The pipeline's data and a container's data don't replace it.

A preview without `--from` follows the first table, tree or list.

```nushell
gui textbox --id name | gui label --from name {|n| $'Hello, ($n)!' } | gui run
```

A hook can replace the pipeline's data by returning a value that isn't an action record, or with `data` in an `update`. Every widget that shows the pipeline's data redraws. See [Hooks](hooks.md).

## Closures

A builder's closure, such as the one in `gui label --from name {|n| ... }`, turns the data into what the widget shows. It gets the data as `$in` and as its first parameter. Closures run in the shell while the window keeps responding, and their widget shows `loading…` until they return. A closure that fails shows its error in the widget.

## Streams

A builder doesn't read a stream piped into it. It keeps the stream and returns at once, and `gui run` shows each row as it arrives, so a table or log grows while the window is open:

```nushell
^tail -f app.log | gui log | gui run
1.. | each {|i| sleep 1sec; {tick: $i, at: (date now)} } | gui table | gui run
```

- Command output arrives a line at a time.
- A label, markdown, preview or image reads its stream whole, since it shows one value.
- A widget keeps the newest 100,000 rows. Past that the oldest go, 12,500 at a time.
- A highlighted row stays highlighted while it's still there.
- New rows move a log to its end.

A stream is read once. If you show a `gui` value that keeps a stream in a second window, that window replays the rows the first one read, as long as the stream had ended. If it hadn't, those rows are gone.

Closing the window stops the reading, but a plugin can't stop the command that makes the stream. The shell waits for it, as it does at the end of any pipeline. `^tail -f` exits the next time it writes after the window closed, or when you press Ctrl-C.

A hook that replaces the pipeline's data with a list gets the stream's next rows added to that list. Any other value is replaced by the next rows.

[`gui debug`](commands/gui-debug.md) reads its streams for up to 5 seconds before it replays its events. Its `live` column says whether one was still going.

## Dates and file sizes

Dates and file sizes print in the formats `$env.config.datetime_format` and `$env.config.filesize` set, as they do in the terminal.

See [Limits](limits.md) for ranges, which aren't streams, and how long the plugin stays loaded while it holds one.
