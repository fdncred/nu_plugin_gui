# `gui tree`

Add an expandable tree of nested data, or of a directory with --walk.

Nested records and lists as folders you open and close, one level per key or index, or a directory's folders and files with `--walk`. One node is highlighted, and its value drives other widgets. A [`gui preview`](gui-preview.md) without `--from` follows the first tree, table or list in the window, and any widget built with `--from <id>` shows the highlighted node's value. Use a tree to browse `$env.config`, a parsed JSON file or a folder.

For rows of records, a [`gui table`](gui-table.md) shows more at once.

## Usage

```text
gui tree [source] [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `source` | `closure(any)`, optional | Closure that turns the --from value or the data into the tree's data. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--data` | `any` | Data for this widget alone, instead of the pipeline's. |
| `--from` | `string` | Id of the widget whose current value (a table's highlighted row, a textbox's text) drives this one. |
| `--walk`, `-w` | `directory` | Show this directory's files and folders. |
| `--title` | `string` | Caption above the tree. |
| `--on-select` | `closure(any)` | Hook run when the highlighted node changes. |
| `--on-submit` | `closure(any)` | Hook run on double-click or Enter. |

## Data

Without `--walk`, a tree shows its `--from` widget's current value, its `--data`, data piped into its own subexpression, or the pipeline's data, the first of these it has, by the rules in [Data](../data.md). A source closure gets that value and returns what the tree shows.

- A record gives a node per key, and a list a node per index.
- A record or list inside it is a folder. Anything else is a leaf, labelled `key: value`.
- An item of a list of records is labelled by its index and its first column, such as `0: serde`.
- A string or number on its own is one leaf, with the path `0`.
- `null`, an empty list or no data shows no nodes.
- When the data has one node at the top, that node starts open.

With `--walk`, the tree shows the directory and ignores the data. A relative directory is under the shell's current directory. Folders come first, then files, each sorted by name, and the tree stops after 10,000 entries. A directory that isn't there shows no nodes. Each node's value is a record:

| Field | Holds |
| --- | --- |
| `name` | The full path |
| `type` | `dir` or `file` |
| `size` | The file's size; folders have none |

## Value

`values.<id>` is `{path, value}` for the highlighted node:

- `path` is the node's place in the data, its keys and indexes joined with dots, such as `deps.1.ver`. With `--walk` it is the node's full path.
- `value` is what's under that node: a leaf's value, a folder's whole record or list, or the `{name, type, size}` record of a file.

The first node starts highlighted. When the tree gets new data, the highlight keeps its path. It shows the new data's node at that path, or `null` when there's none.

```nushell
{name: demo, deps: [{name: serde, ver: 1} {name: tokio, ver: 2}]}
| gui tree --id t
| gui debug --events [{select: t, path: deps.1}]
| get values.t
# => {path: "deps.1", value: {name: tokio, ver: 2}}
```

A key with a dot in it makes a path that reads the same as a nested one, and the tree then finds whichever node comes first.

A hook gives the tree new data with `{action: update, values: {<id>: <data>}}`. The tree drops its `--from` and its closure, so it keeps that data until a hook sets more. A hook can't move a tree's highlight. `select` works on tables, lists, selects and radios, and for a tree it shows a warning toast. See [Hooks](../hooks.md).

## Events

In a hook, `$s.event` is `{id, kind, value}`:

| Kind | Fires when | Hook | `value` |
| --- | --- | --- | --- |
| `select` | The highlighted node changes | `--on-select` | The tree's value, `{path, value}` |
| `submit` | A submit, which only `gui debug` sends | `--on-submit` | The node's value alone |

```nushell
{id: t, kind: select, value: {path: "flags.fast", value: true}}
```

`gui debug` replays them with `{select: <id>, path: 'a.b'}` and `{submit: <id>}`. For a `--walk` tree the path is the node's full path. Without `--on-submit`, a submit closes the window, and `gui run` returns the highlighted node's value as `selected`.

## Keys and mouse

- Up and Down move the highlight, and wrap around at the ends.
- Right opens the highlighted folder and Left closes it.
- A click highlights a node, and opens or closes it when it's a folder.
- Enter and a double-click don't submit in a window. Enter does nothing, and a double-click opens a folder and closes it again.
- Esc closes the window, unless a [`gui bind`](gui-bind.md) takes `escape`.
- When labels are wider than the tree, it scrolls sideways.

## Searching

[`gui search`](gui-search.md) keeps the nodes whose label matches, each with everything under it, and the folders that lead to them, which it opens. A label is the text the tree draws, such as `ver: 2` or `0: serde`, and for a `--walk` tree, the file name.

A search doesn't move the highlight. The highlighted node can be hidden, and `values.<id>` still reports it.

## Colors

The nodes of a `--walk` tree draw in their `LS_COLORS`, as `ls` colors them. In a data tree, the value in a `key: value` label takes `$env.config.color_config`'s color for its type. See [Colors](../colors.md).

## Examples

From `help gui tree`:

Browse the config.

```nushell
$env.config | gui tree | gui run
```

Browse a directory with a preview pane.

```nushell
gui split [(gui tree --walk .) (gui preview)] | gui run
```

Highlight a node without a window.

```nushell
({a: {b: 1}} | gui tree --id t | gui debug --events [{select: t, path: a.b}]).values.t.value
```

The node's value is what a `--from` widget gets:

```nushell
{name: demo, flags: {fast: true, quiet: false}}
| gui tree --id t
| gui label --id shown --from t {|v| $v | to nuon }
| gui debug --events [{select: t, path: flags}]
| get values.shown
# => "{fast: true, quiet: false}"
```

A list of records is labelled by each item's first column, and a search opens the way to a match:

```nushell
{deps: [{name: serde, ver: 1} {name: tokio, ver: 2}]}
| gui search --id q
| gui tree --id t
| gui debug --events [{change: q, value: tokio}]
| get widgets.1
# => {id: t, kind: tree, nodes: 1, open: [deps]}
```

A tree of the record in the highlighted table row:

```nushell
[[name meta]; [a {size: 1}] [b {size: 2, tags: [x y]}]]
| gui table --id t --columns [name]
| gui tree --id meta --from t {|row| $row.meta }
| gui debug --events [{select: t, index: 1} {select: meta, path: tags.1}]
| get values.meta
# => {path: "tags.1", value: y}
```

A file's node in a `--walk` tree:

```nushell
gui tree --id t --walk docs/screenshots | gui debug --events [{select: t, path: ($env.PWD | path join docs screenshots tour.png)}] | get values.t.value | columns
# => [name, type, size]
```

## See also

- [`gui table`](gui-table.md), for rows of records
- [`gui preview`](gui-preview.md), which shows the highlighted file or value
- [`gui search`](gui-search.md), which filters the nodes
- [Data](../data.md), [The state record](../state.md) and [Hooks](../hooks.md)
