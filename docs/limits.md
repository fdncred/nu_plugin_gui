# Limits

- While a `gui` value that keeps a stream is around, the plugin stays loaded, even past `$env.config.plugin_gc`'s timeout, since the shell would otherwise cancel the stream. It stops as usual once the last such value is dropped.
- A range such as `1..` isn't a stream. A builder takes its first 100,000 numbers.
- A widget keeps the newest 100,000 rows of a stream. See [Data](data.md#streams).
- Only the date and file size formats come from `$env.config`. The rest of the shell's config, such as float precision, stays at Nushell's defaults. The plugin reads the config as a plain value, because asking the shell for its `Config` breaks the plugin connection when the shell is newer than the plugin's crates.
- Images load from files, not URLs.
- `from md` rows without their file, as in `$text | from md | gui markdown`, lose emphasis and block quotes, because the rows don't record them. Rows from `open` read their lines back from the file instead, unless a row no longer matches it.
- Comments inside a code block come out of `nu-highlight` in the block's color, not muted as they are in a terminal.
- `gui tree --walk` reads at most 10,000 entries.
- `demo regex` finds each capture group by its text inside the match, so a group nested in another, or whose text appears earlier in the match, can be lit in the wrong place. Nushell has no command that gives a group's offsets.
- The GUI has been opened on macOS only. On Windows 10 the plugin builds and its tests pass, which needs no window. On Linux it has only been checked with clippy, cross-compiled from macOS.
