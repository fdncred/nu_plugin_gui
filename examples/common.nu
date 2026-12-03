# What the demos share. Not a demo itself: each demo file uses the parts it needs.

# Every process, the biggest `column` (cpu or mem) first. `ps` can't read the
# CPU and memory of some processes, such as another user's, and gives null;
# those go last, with blank cells.
export def procs-by [column: string] {
    let all = ps | select pid name cpu mem
    let known = $all
    | where cpu != null
    | sort-by ([$column] | into cell-path) --reverse
    | update cpu { math round --precision 1 }
    $known ++ ($all | where cpu == null)
}

# Show a utility's GUI: in a window, in the terminal, or, with `events`,
# replayed by `gui debug`. Returns what `gui run` or `gui debug` returns.
# `$env.GUI_DEMO_SNAPSHOT = {path: x.png, theme?: light, size?: [880 544]}`
# saves the window to that PNG, in that theme and size, and closes it. The
# README's screenshots are drawn that way.
export def show [
    title: string
    term: bool
    events: any
    --size: any
    --theme: any
    --refresh: any
    hook?: closure
] {
    let gui = $in
    if $events != null {
        let state = if $hook == null {
            $gui | gui debug --events $events
        } else {
            $gui | gui debug --events $events $hook
        }
        # A hook that fails shows a red toast in a window, and a closure that
        # fails shows its error in its widget; here both are errors.
        let failed = $state.notices | where level == error
        if ($failed | is-not-empty) {
            error make {msg: $"($title): a hook failed: ($failed.0.message)"}
        }
        let broken = widget-errors $state.widgets
        if ($broken | is-not-empty) {
            error make {msg: $"($title): ($broken | str join '; ')"}
        }
        $state
    } else {
        # A flag given null is left out, but a closure argument can't be.
        let shot = $env.GUI_DEMO_SNAPSHOT?
        let size = $shot.size? | default $size
        let theme = $shot.theme? | default $theme
        if $hook == null {
            $gui | gui run --title $title --term=$term --size=$size --snapshot=$shot.path? --theme=$theme
        } else {
            $gui
            | gui run --title $title --term=$term --size=$size --snapshot=$shot.path? --theme=$theme --refresh=$refresh $hook
        }
    }
}

# `path` with the home directory written `~`, for a label.
export def tilde [path: string] {
    let home = $nu.home-dir
    # A folder beside home whose name starts the same (`/Users/me-old`) is
    # not under it, so only home itself and paths below it shorten.
    if $path == $home {
        '~'
    } else if ($path | str starts-with ($home + (char psep))) {
        '~' + ($path | str substring ($home | str length)..)
    } else {
        $path
    }
}

# The errors widgets show in a `gui debug` record, children included.
def widget-errors [widgets: list] {
    mut errors = []
    for w in $widgets {
        if ($w.error? != null) {
            $errors = ($errors | append $"($w.id): ($w.error)")
        }
        $errors = ($errors | append (widget-errors ($w.children? | default [])))
    }
    $errors
}

# Every closure in `value`, records and lists searched, in the order
# `to nuon` writes them.
def closures-in [value: any]: nothing -> list {
    let kind = $value | describe
    if $kind == closure {
        [$value]
    } else if ($kind | str starts-with record) {
        $value | values | each {|v| closures-in $v } | flatten
    } else if ($kind | str starts-with list) or ($kind | str starts-with table) {
        $value | each {|v| closures-in $v } | flatten
    } else {
        []
    }
}

# `value` as NUON with each closure written as its source, not as the quoted
# string `to nuon --serialize` makes of it, so `nu-highlight` colors closures
# as code. Each closure's quoted form is swapped for its source in turn.
export def nuon-code [value: any]: nothing -> string {
    let nuon = $value | to nuon --indent 2 --serialize
    closures-in $value | reduce --fold $nuon {|closure, text|
        $text | str replace ($closure | to nuon --serialize) (view source $closure)
    }
}
