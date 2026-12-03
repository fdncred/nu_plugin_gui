# `demo confirm`. Load it with `use examples/confirm.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

# Ask a yes-or-no question. True for yes; false for no, Escape or closing.
#
#   if (demo confirm 'Delete the build folder?') { rm --trash --recursive target }
export def "demo confirm" [
    message: string
    --yes: string = 'Yes'
    --no: string = 'No'
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
]: nothing -> bool {
    gui label $message --size large
    | gui row [
        (gui button $yes --id yes --variant primary {|| {action: submit, selected: true} })
        (gui button $no --id no {|| {action: submit, selected: false} })
    ]
    | gui bind escape {|| {action: quit} }
    | show Confirm $term $events --size [420 150]
    | $in.selected == true
}
