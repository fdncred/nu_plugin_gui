# `demo disk`. Load it with `use examples/disk.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show tilde]

# What's in a folder, biggest first. Folders are measured with `du`.
def disk-rows [dir: path] {
    ls -a $dir
    | par-each {|f|
        let size = if $f.type == dir {
            try { du $f.name | get 0.physical } catch { 0b }
        } else {
            $f.size
        }
        {name: ($f.name | path basename), type: $f.type, size: $size, path: ($f.name | path expand)}
    }
    | sort-by size --reverse
}

# See what takes up a folder: a chart and a table, biggest first.
# Double-click a folder to go into it; Up goes back. Returns the last folder.
export def "demo disk" [
    dir: path = .
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let open_row = {|s|
        let row = $s.values.items.row
        if $row.type != dir {
            return {action: notify, message: $"($row.name) is a file of ($row.size)", level: info}
        }
        {action: update, data: (disk-rows $row.path), values: {here: (tilde $row.path)}}
    }
    # The label holds the folder shown, with the home directory as `~`.
    let go_up = {|s|
        let parent = $s.values.here | path expand | path dirname
        {action: update, data: (disk-rows $parent), values: {here: (tilde $parent)}}
    }
    let dir = $dir | path expand
    let done = disk-rows $dir
    | gui row [
        (gui button Up --id up $go_up)
        (gui label (tilde $dir) --id here --bold)
    ]
    | gui split --vertical --sizes ['40%' '1fr'] [
        (gui chart --kind bar --x name --y size --title 'Largest items' {|rows| $rows | first 12 })
        (gui table --id items --columns [name type size] --on-submit $open_row)
    ]
    | gui label 'Double-click a folder to open it' --status
    | show 'Disk usage' $term $events --size [900 640]
    $done.values.here | path expand
}
