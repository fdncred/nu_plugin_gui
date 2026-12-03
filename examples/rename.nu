# `demo rename`. Load it with `use examples/rename.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show tilde]

# The renames a find and replace would make in a folder. `change` says
# what happens: rename, nothing, or why not (the name is taken, or two
# files would get the same one).
def rename-plan [dir: path, find: string, replace: string, regex: bool] {
    let plan = ls $dir | where type == file | each {|f|
        let old = $f.name | path basename
        let new = if ($find | is-empty) {
            $old
        } else if $regex {
            try { $old | str replace --all --regex $find $replace } catch { $old }
        } else {
            $old | str replace --all $find $replace
        }
        {old: $old, new: $new}
    }
    let taken = $plan | get old
    let clashes = $plan | where old != new | get new | uniq --repeated
    $plan | each {|p|
        let change = if $p.new == $p.old {
            ''
        } else if ($p.new in $clashes) {
            'clash'
        } else if ($p.new in $taken) {
            'name taken'
        } else {
            'rename'
        }
        $p | insert change $change
    }
}

# Rename many files at once with find and replace, plain or regex, and see
# every new name before anything changes. Returns the folder's file names.
export def "demo rename" [
    dir: path = .
    --find: string = ''     # Text to start the Find box with.
    --replace: string = ''  # Text to start the Replace box with.
    --term                  # Draw in the terminal.
    --events: list          # Replay these gui debug events instead of showing it.
] {
    let dir = $dir | path expand
    let plan_of = {|s| rename-plan $dir $s.values.find $s.values.replace $s.values.regex }
    let preview = {|s| {action: update, values: {plan: (do $plan_of $s)}} }
    let apply = {|s|
        let todo = do $plan_of $s | where change == rename
        for r in $todo {
            mv --no-clobber ($dir | path join $r.old) ($dir | path join $r.new)
        }
        {action: notify, message: $"Renamed ($todo | length) files", level: success, values: {plan: (do $plan_of $s)}}
    }
    gui form [
        (gui textbox --id find --label Find --value $find --focus --on-change $preview)
        (gui textbox --id replace --label 'Replace with' --value $replace --on-change $preview)
        (gui switch 'Regular expression' --id regex --label Mode --on-change $preview)
    ]
    | gui table --id plan --data (rename-plan $dir $find $replace false) --columns [old new change] --paths [old new]
    | gui row [
        (gui button Rename --id rename --variant primary $apply)
        (gui button Close --id close {|| {action: quit} })
    ]
    | gui label (tilde $dir) --status
    | show 'Rename files' $term $events --size [820 560]
    ls $dir | where type == file | get name | path basename
}
