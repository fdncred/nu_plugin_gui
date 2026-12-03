# `demo pick`. Load it with `use examples/pick.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

# Pick from what's piped in, with a search box. Returns the picked row, the
# ticked rows with --multi, or nothing when cancelled.
#
#   ls | demo pick | get name
#   ps | demo pick --multi | each { kill $in.pid }
export def "demo pick" [
    --title: string = 'Pick'
    --multi         # Tick several rows.
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let done = $in
    | gui search --id find --for [rows] --placeholder 'Type to filter' --focus
    | gui table --id rows --multi=$multi
    | gui row [
        (gui button OK --id ok --variant primary {|| {action: submit} })
        (gui button Cancel --id cancel {|| {action: quit} })
    ]
    | show $title $term $events --size [640 480]
    if $done.action == submit { $done.selected }
}
