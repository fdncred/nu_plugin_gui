# `gui date`

Add a date picker: a field that opens a calendar.

A field that shows a day as `YYYY-MM-DD`. A click on it opens a calendar, and a click on a day picks that day and closes the calendar. The value is a Nushell date, so a hook can add a duration to it or format it.

## Usage

```text
gui date [flags]
```

| Input | Output |
| --- | --- |
| `any` | `gui` |
| `gui` | `gui` |
| `nothing` | `gui` |

## Flags

| Flag | Type | Description |
| --- | --- | --- |
| `--id` | `string` | Widget id. Keys `values` in the result; --from and hooks refer to it. |
| `--focus` | switch | Start with keyboard focus here. |
| `--width` | `any` | Width: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--height` | `any` | Height: pixels (200), a percent ('30%') or a share of the free space ('1fr'). |
| `--disabled` | switch | Draw the control greyed out and ignore input. |
| `--label` | `string` | Caption shown above the control inside `gui form`. |
| `--value` | `any` | Starting date: a date, or 'YYYY-MM-DD' text. |
| `--placeholder` | `string` | Hint shown while no day is picked. |
| `--on-change` | `closure(any)` | Hook run when a day is picked. |

## Value

`values.<id>` holds a date, or `null` before you pick a day. A day you pick in the calendar is local midnight on that day, the date that `'2026-12-17' | into datetime` gives.

`--value` takes a date or `'YYYY-MM-DD'` text. Text becomes local midnight on that day:

```nushell
(gui date --id d --value '2026-12-03' | gui debug).values.d == ('2026-12-03' | into datetime)
# => true
```

A date keeps its time and offset, and the field shows the day the date falls on in that offset. An unquoted `2026-12-03` is a date literal, which Nushell reads as midnight UTC, so quote it for local midnight. Empty text starts the field empty, and other text is an error.

A hook sets the day by returning `{action: update, values: {<id>: '2026-12-25'}}`, with a date, `'YYYY-MM-DD'` text or RFC 3339 text such as `'2026-12-03T10:30:00+02:00'`. `null` or `''` clears it. Anything else leaves the day as it was and shows a warning toast. A hook that sets the day doesn't run `--on-change`.

## Events

Picking a day fires a `change` event, and `--on-change` runs with it. Where local time is six hours behind UTC, `$s.event` in the hook is:

```nushell
{id: due, kind: change, value: 2026-12-17T00:00:00-06:00}
```

`gui debug` replays a pick with `{change: <id>, value: '2026-12-17'}`, or with a date. Clearing the day fires the event with `null`.

## Keys and mouse

- A click on the field opens the calendar. Only a click opens it.
- A click on a day picks it and closes the calendar.
- Backspace or Delete, with the focus on the field, clears the day.
- `--disabled` draws it greyed out, and a click doesn't open it.

## Examples

From `help gui date`:

Ask for a day, starting from today.

```nushell
gui form [(gui date --id due --value (date now) --label Due)] | gui run | get values.due
```

The value is a date.

```nushell
(gui date --id d --value 2026-12-03T00:00:00+09:00 | gui debug).values.d
```

A label that names the weekday of the day picked:

```nushell
gui date --id due --value '2026-12-03'
| gui label --id day --from due {|d| if $d == null { 'no day' } else { $d | format date '%A' } }
| gui debug --events [{change: due, value: '2026-12-25'}]
| get values.day
# => Friday
```

A button that moves the day a week on:

```nushell
gui date --id due --value '2026-12-03'
| gui button 'Next week' --id next {|s| {action: update, values: {due: ($s.values.due + 1wk)}} }
| gui debug --events [{click: next}]
| get values.due
| format date '%Y-%m-%d'
# => 2026-12-10
```

Text from a hook that isn't a date keeps the old day and warns:

```nushell
gui date --id due --value '2026-12-03'
| gui button Later --id later {|| {action: update, values: {due: 'next week'}} }
| gui debug --events [{click: later}]
| get notices.0.message
# => update: due: use a date, such as 2026-12-03 or (date now)
```

## See also

- [`gui form`](gui-form.md), which shows `--label` above the field
- [`gui color`](gui-color.md), the other picker
- [The state record](../state.md) and [Hooks](../hooks.md)
