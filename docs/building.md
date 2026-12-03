# Building a GUI

A GUI is a `gui` value that builders add widgets to. Each builder takes nothing, a `gui` value, or plain data, and returns a `gui` value with one more widget. [`gui run`](commands/gui-run.md) opens it in a window and returns a record when the window closes. [`gui debug`](commands/gui-debug.md) runs it with no window.

```nushell
gui label 'Sign in' --size h2
| gui form [
    (gui textbox --id name --label Name)
    (gui textbox --id pass --label Password --password)
    (gui select [admin user guest] --id role --label Role)
]
| gui checkbox 'Remember me' --id remember
| gui row [(gui button 'Sign in' --variant primary {|| {action: submit} }) (gui button Cancel {|| {action: quit} })]
| gui run
| get values
```

![A sign-in form](screenshots/form.png)

## Top level and containers

Widgets added one after another stack top to bottom. A container takes its children as a list, and each child is built in its own subexpression:

```nushell
gui row [(gui button Back {|| }) (gui button Next {|| })]
```

| Container | Lays its children out |
| --- | --- |
| [`gui row`](commands/gui-row.md) | Side by side |
| [`gui column`](commands/gui-column.md) | Top to bottom, scrolling with `--scroll` |
| [`gui split`](commands/gui-split.md) | In panes you can resize by dragging |
| [`gui tab`](commands/gui-tab.md) | As a page of a tab bar. Tabs next to each other share one bar |
| [`gui box`](commands/gui-box.md) | Inside a titled outline |
| [`gui form`](commands/gui-form.md) | As rows, each with its child's `--label` in front |

Containers nest, so a split can hold a column that holds a row.

Plain data piped straight into `gui run` opens as a table, so `ps | gui run` works with no builder at all.

## Ids

Every widget has an id. Set it with `--id`, or the builder picks one from the widget's kind and its place, such as `table-0` or `label-1`. Ids key the `values` record that hooks get and `gui run` returns, and `--from`, hooks and `gui debug` events use them to name a widget. Give an id to anything a hook or another widget refers to, since a picked id changes when you add a widget before it.

## Flags every builder takes

| Flag | Does |
| --- | --- |
| `--id` | Names the widget |
| `--focus` | Starts with the keyboard focus on the widget. On a widget that takes no keys, such as a label or a container, it only sets the state record's `focused` |
| `--width`, `--height` | Size the widget (see below) |

A size is a number of pixels like `200`, a percent of the container like `'30%'`, or a share of the free space like `'1fr'`. Two widgets with `'1fr'` and `'2fr'` split the free space one to two. Tables, trees, lists, logs, previews, markdown, images, charts, splits and tabs stretch to fill the space they get. A row, column or box stretches when it holds one of those. Forms and other widgets keep their natural size unless you give one. `--width` and `--height` have no effect on a menu, a tab, a direct child of a form, or a pane of a split.

## Flags inputs take

The inputs (button, checkbox, switch, slider, number, date, color, textbox, select, radio) also take these:

| Flag | Does |
| --- | --- |
| `--disabled` | Draws the control greyed out and ignores clicks and keys |
| `--label` | Puts a caption above a textbox, number, slider, date, color, select or radio inside [`gui form`](commands/gui-form.md). Outside a form it shows nothing. A button, checkbox or switch shows its own label instead, and the form ignores its `--label` |

[`gui progress`](commands/gui-progress.md) takes `--label` too.

## What comes next

- [Data](data.md) says where a table, tree, list or preview gets what it shows.
- [Hooks](hooks.md) make buttons, keys and changes do things.
- [The state record](state.md) is what hooks get and `gui run` returns.
