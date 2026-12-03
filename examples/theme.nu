# `demo theme`. Load it with `use examples/theme.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

# Every kind of control, to see the light and dark themes. The Dark mode
# switch flips between them; the settings button or Cmd-, (Ctrl-, on Linux
# and Windows) also picks one, or follows the system. Returns the values.
export def "demo theme" [
    --dark          # Start in the dark theme.
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let flip = {|s| {action: update, theme: (if $s.values.dark { 'dark' } else { 'light' })} }
    let files = [
        [name type size modified];
        [README.md file 14.8kB 2026-11-28]
        [src dir 288B 2026-11-29]
        [Cargo.toml file 4.0kB 2026-11-29]
        [notes.txt file 1.2kB 2026-11-20]
    ]
    let done = gui row [
        (gui label 'Controls' --size h2)
        (gui switch 'Dark mode' --id dark --checked=$dark --on-change $flip)
    ]
    | gui row [
        (gui button Primary --id primary --variant primary {|| {action: notify, message: 'Primary pressed', level: success} })
        (gui button Default --id default {|| {action: notify, message: 'Default pressed', level: info} })
        (gui button Outline --id outline --variant outline {|| null })
        (gui button Ghost --id ghost --variant ghost {|| null })
        (gui button Danger --id danger --variant danger {|| {action: notify, message: 'Danger pressed', level: error} })
    ]
    | gui split --sizes ['50%' '1fr'] [
        (gui form [
            (gui textbox --id name --label Name --placeholder 'Ada Lovelace')
            (gui select [Small Medium Large] --id size --label Size --selected 1)
            (gui slider --id volume --label Volume --min 0 --max 100 --value 60)
            (gui radio [One Two Three] --id pick --label Pick --horizontal --selected 0)
        ])
        (gui column [
            (gui checkbox 'A checkbox' --id check --checked)
            (gui switch 'A switch' --id toggle)
            (gui progress --id bar --value 0.6 --label Progress)
            (gui label 'Muted text' --muted)
            (gui table --id files --data $files)
        ])
    ]
    | gui label 'A status line' --status
    | show Theme $term $events --size [900 600] --theme (if $dark { 'dark' } else { 'light' })
    if $events != null { $done } else { $done.values }
}
