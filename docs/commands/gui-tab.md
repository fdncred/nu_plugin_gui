# `gui tab`

Group widgets as a page of a tab bar. Neighbouring tabs share one bar.

Each `gui tab` adds one page, with its title in the bar above the pages. Click a title to show that page. Use tabs for views that don't need to show at the same time, such as files on one page and processes on another.

Widgets on a page that doesn't show still keep their values, and hooks can still set them.

## Usage

```text
gui tab <title> <children> [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Parameters

| Name | Type | Description |
| --- | --- | --- |
| `title` | `string` | Tab title. |
| `children` | `list<any>` | Widgets on this page. |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |

## Value

`values.<id>` is `true` while the tab's page shows and `false` while it doesn't. The first page of each bar shows when the window opens.

```nushell
gui tab Files [(gui label a)] | gui tab Processes [(gui label b)] | gui debug | select page values | to nuon
# => {page: 0, values: {"tab-0": true, "label-0": a, "tab-1": false, "label-1": b}}
```

`page` in the state record is the index of the page the first bar shows, counted from 0. It covers the first bar only. For any other bar, read its tabs' values.

A hook shows a page with `{action: update, values: {<tab id>: true}}`. Setting a tab to `false` does nothing. See [Hooks](../hooks.md).

## Events

Switching pages runs no hook. A hook that wants the page reads `page` or the tabs' values when something else fires it.

`gui debug` replays a click on a title with `{page: <tab id>, index: n}`. The id can be any tab in the bar, and `n` counts from 0.

## Layout

- Tabs next to each other form one bar, at the root or among one container's children. Any widget between two tabs starts a new bar, even a `--status` label or a `gui menu`, which draw elsewhere. A `gui bind` or `gui panel` between them doesn't, since neither is a widget.
- A tab bar stretches to fill the space it gets.
- A page stacks its children top to bottom below the bar, as a [`gui column`](gui-column.md) does.
- A tab's own `--width` and `--height` don't apply. Size the widgets on the page instead.
- `--focus` belongs on a control on the page. On the tab itself it only sets `focused` in the state record.

## Keys and mouse

- Click a title to show its page.
- The bar takes no keys. Bind one with [`gui bind`](gui-bind.md), as the examples below do.

## Examples

From `help gui tab`:

Two pages.

```nushell
gui tab Files [(ls | gui table)] | gui tab Processes [(ps | gui table)] | gui run
```

A click on the second title, replayed without a window:

```nushell
gui tab Files --id files [(gui label a)]
| gui tab Processes --id procs [(gui label b)]
| gui debug --events [{page: files, index: 1}]
| select page values | to nuon
# => {page: 1, values: {files: false, "label-0": a, procs: true, "label-1": b}}
```

F1 and F2 show the first and second page:

```nushell
gui tab Files --id files [(gui label a)]
| gui tab Processes --id procs [(gui label b)]
| gui bind f1 {|| {action: update, values: {files: true}} }
| gui bind f2 {|| {action: update, values: {procs: true}} }
| gui debug --events [{key: f2}]
| get page
# => 1
```

F3 flips between two pages:

```nushell
gui tab Files --id files [(gui label a)]
| gui tab Processes --id procs [(gui label b)]
| gui bind f3 {|s| {action: update, values: {(if $s.page == 0 { 'procs' } else { 'files' }): true}} }
| gui debug --events [{key: f3} {key: f3} {key: f3}]
| get page
# => 1
```

Two bars, split by a separator. `page` follows the first bar, and the second bar's page shows in its tabs' values:

```nushell
gui tab A --id a [(gui label 1)] | gui tab B --id b [(gui label 2)]
| gui separator
| gui tab C --id c [(gui label 3)] | gui tab D --id d [(gui label 4)]
| gui debug --events [{page: d, index: 1}]
| {page: $in.page, tabs: ($in.values | select a b c d)} | to nuon
# => {page: 0, tabs: {a: true, b: false, c: false, d: true}}
```

## See also

- [`gui bind`](gui-bind.md), to switch pages with a key
- [`gui split`](gui-split.md), to show views side by side instead
- [Hooks](../hooks.md) and [The state record](../state.md)
