# `demo todo`. Load it with `use examples/todo.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show tilde]

def todo-load [file: path] {
    if ($file | path exists) { open $file } else { [] }
}

# Saves the tasks and returns them as the table shows them, with `done`
# as a box ticked or not. The file keeps the bools.
def todo-save [file: path, items: list] {
    $items | to nuon | save -f $file
    todo-view $items
}

def todo-view [items: list] {
    $items | update done {|t| if $t.done { '[x]' } else { '[ ]' } }
}

# A to-do list kept in a nuon file. Enter adds a task, double-click ticks
# one off, Clear done drops the finished ones. Returns the list.
export def "demo todo" [
    file: path = '~/.todo.nuon'
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let file = $file | path expand
    let add = {|s|
        let task = $s.values.task | str trim
        if ($task | is-empty) { return null }
        let items = todo-load $file | append {done: false, task: $task, added: (date now | format date '%Y-%m-%d %H:%M')}
        {action: update, values: {tasks: (todo-save $file $items), task: ''}}
    }
    let toggle = {|s|
        let index = $s.values.tasks.index
        let items = todo-load $file
        if $index == null or $index >= ($items | length) { return null }
        let items = $items | update $index {|t| $t | update done (not $t.done) }
        {action: update, values: {tasks: (todo-save $file $items)}}
    }
    let clear = {|s| {action: update, values: {tasks: (todo-save $file (todo-load $file | where not done))}} }
    gui row [
        (gui textbox --id task --placeholder 'New task' --width '1fr' --focus --on-submit $add)
        (gui button Add --id add --variant primary $add)
    ]
    | gui table --id tasks --data (todo-view (todo-load $file)) --columns [done task added] --on-submit $toggle
    | gui row [
        (gui button 'Tick off' --id toggle $toggle)
        (gui button 'Clear done' --id clear --variant danger $clear)
    ]
    | gui label (tilde $file) --status
    | show 'To do' $term $events --size [640 480]
    todo-load $file
}
