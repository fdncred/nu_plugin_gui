# Demos for nu_plugin_gpui. Load them with `use examples/demos.nu *`, then
# run `demo files`, `demo form` and so on. Each returns what `gui run` returns.

# A file browser: pick a file, see it beside the list.
export def "demo files" [dir: path = .] {
    # `ls $dir` would give full paths; inside the directory the names stay
    # short, and the preview reads them relative to it.
    cd $dir
    ls
    | sort-by type name
    | gui split --sizes ['40%' '1fr'] [
        (gui table --columns [name type size])
        (gui preview)
    ]
    | gui label --status $env.PWD
    | gui run --title Files
}

# A sign-in form. Submit returns every field's value.
export def "demo form" [] {
    gui label 'Sign in' --size h2
    | gui form [
        (gui textbox --id name --label Name --placeholder 'Ada Lovelace')
        (gui textbox --id pass --label Password --password)
        (gui select [admin user guest] --id role --label Role --selected 1)
    ]
    | gui checkbox 'Remember me' --id remember
    | gui row [
        (gui button 'Sign in' --variant primary {|s|
            if ($s.values.name | is-empty) {
                {action: notify, message: 'Name is empty', level: warning}
            } else {
                {action: submit}
            }
        })
        (gui button Cancel {|| {action: quit} })
    ]
    | gui run --title 'Sign in'
    | get values
}

# A counter: a button hook updates a label.
export def "demo counter" [] {
    gui label 0 --id count --size h1
    | gui row [
        (gui button '-1' {|s| {action: update, values: {count: (($s.values.count | into int) - 1)}} })
        (gui button '+1' --variant primary {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} })
    ]
    | gui run --title Counter --size [320 200]
}

# A clock and a log that grows once a second.
export def "demo clock" [] {
    gui label --id now --size h2 (date now | format date '%T')
    | gui log --id log
    | gui run --title Clock --size [420 360] --refresh 1sec {|s|
        let t = date now | format date '%T'
        {action: update, values: {now: $t, log: ($s.values.log | append $t)}}
    }
}

# Processes as a chart and a table, refreshed every two seconds.
export def "demo procs" [] {
    let top = {|| ps | sort-by mem -r | first 10 | select name pid mem cpu }
    do $top
    | gui split --vertical [
        (gui chart --kind bar --x name --y mem --title 'Memory, top 10')
        (gui table --id procs)
    ]
    | gui run --title Processes --refresh 2sec {|| do $top }
}

# Browse nested data, such as your config.
export def "demo config" [] {
    $env.config
    | gui split --sizes ['35%' '1fr'] [
        (gui tree --id tree)
        (gui preview --from tree {|node| $node | to nuon --indent 2 })
    ]
    | gui search --placeholder 'filter top-level keys'
    | gui run --title Config
}

# Tabs, a slider driving a label, and a menu bar.
export def "demo tour" [] {
    gui menu --id menu [
        {name: File, items: [
            {name: 'Say hello', key: cmd-h, action: {|| {action: notify, message: hello, level: success} }}
            '-'
            {name: Close, key: cmd-q, action: {|| {action: quit} }}
        ]}
    ]
    | gui tab Controls [
        (gui slider --id size --min 8 --max 48 --value 16)
        (gui label --from size {|n| $"($n) px" } --size h3)
        (gui switch 'Dark mode' --id dark)
        (gui radio [small medium large] --id fit --horizontal --selected 1)
        (gui progress --value 0.4 --label Progress)
    ]
    | gui tab Readme [(open --raw README.md | gui markdown)]
    | gui tab Files [(ls | gui table)]
    | gui run --title Tour
}

# ---------------------------------------------------------------------------
# Utilities, from a one-line question to a system dashboard. Each takes
# --term to draw in the terminal, and --events to replay `gui debug` events
# with no window at all, which is how test-demos.nu checks them.
# ---------------------------------------------------------------------------

# Show a utility's GUI: in a window, in the terminal, or, with `events`,
# replayed by `gui debug`. Returns what `gui run` or `gui debug` returns.
def show [
    title: string
    term: bool
    events: any
    --size: any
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
    } else if $refresh == null and $size == null {
        $gui | gui run --title $title --term=$term
    } else if $refresh == null {
        $gui | gui run --title $title --term=$term --size $size
    } else if $size == null {
        $gui | gui run --title $title --term=$term --refresh $refresh $hook
    } else {
        $gui | gui run --title $title --term=$term --size $size --refresh $refresh $hook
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

# A file size in every unit.
def size-table [amount: string, unit: string] {
    let size = try { $"($amount | str trim)($unit)" | into filesize } catch { null }
    if $size == null {
        return [{unit: '', value: $"not a size: '($amount)' ($unit)"}]
    }
    [B kB MB GB TB KiB MiB GiB TiB] | each {|u| {unit: $u, value: ($size | format filesize $u)} }
}

# Convert a file size between units as you type. Returns the size.
export def "demo convert" [
    amount: string = '1'
    unit: string = 'GB'
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    const UNITS = [B kB MB GB TB KiB MiB GiB TiB]
    let refresh = {|s| {action: update, values: {sizes: (size-table $s.values.amount $s.values.unit)}} }
    let done = gui form [
        (gui textbox --id amount --label Amount --value $amount --focus --on-change $refresh)
        (gui select $UNITS --id unit --label Unit --selected ($UNITS | enumerate | where item == $unit | get -o 0.index | default 3) --on-change $refresh)
    ]
    | gui table --id sizes --data (size-table $amount $unit)
    | show 'Size converter' $term $events --size [420 480]
    try { $"($done.values.amount | str trim)($done.values.unit)" | into filesize }
}

# A value as text: strings as they are, lists one item a line.
def value-text [value: any] {
    let kind = $value | describe
    if $kind == string {
        $value
    } else if ($kind | str starts-with list) {
        $value | each {|v| try { $v | into string } catch { $v | to nuon } } | str join (char nl)
    } else {
        try { $value | to nuon --indent 2 } catch { $kind }
    }
}

# Browse environment variables: filter, read a whole value, return the picked one.
#
#   demo env | get value
export def "demo env" [
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let done = $env
    | transpose name value
    | each {|v| {name: $v.name, value: (value-text $v.value)} }
    | sort-by name
    | gui search --id find --for [vars] --placeholder 'Filter names and values' --focus
    | gui split --sizes ['45%' '1fr'] [
        (gui table --id vars)
        (gui preview --from vars {|v| $v.value })
    ]
    | gui label 'Double-click or Enter returns a variable' --status
    | show Environment $term $events --size [960 600]
    if $done.action == submit { $done.selected }
}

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
        {action: update, data: (disk-rows $row.path), values: {here: $row.path}}
    }
    let go_up = {|s|
        let parent = $s.values.here | path dirname
        {action: update, data: (disk-rows $parent), values: {here: $parent}}
    }
    let dir = $dir | path expand
    let done = disk-rows $dir
    | gui row [
        (gui button Up --id up $go_up)
        (gui label $dir --id here --bold)
    ]
    | gui split --vertical --sizes ['40%' '1fr'] [
        (gui chart --kind bar --x name --y size --title 'Largest items' {|rows| $rows | first 12 })
        (gui table --id items --columns [name type size] --on-submit $open_row)
    ]
    | gui label 'Double-click a folder to open it' --status
    | show 'Disk usage' $term $events --size [900 640]
    $done.values.here
}

def clock [seconds: int] {
    let m = $seconds // 60 | into string | fill --alignment right --character '0' --width 2
    let s = $seconds mod 60 | into string | fill --alignment right --character '0' --width 2
    $"($m):($s)"
}

def clock-seconds [clock: string] {
    let parts = $clock | split row ':' | into int
    $parts.0 * 60 + $parts.1
}

# A countdown timer: set the minutes, switch it on, get a toast at zero.
export def "demo timer" [
    minutes: int = 25
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let tick = {|s|
        if not $s.values.running { return null }
        let total = $s.values.minutes * 60
        let left = (clock-seconds $s.values.left) - 1
        if $left <= 0 {
            return {
                action: notify, message: "Time's up!", level: success
                values: {running: false, left: (clock 0), bar: 1.0}
            }
        }
        {action: update, values: {left: (clock $left), bar: (1 - $left / $total)}}
    }
    let reset = {|s| {action: update, values: {running: false, left: (clock ($s.values.minutes * 60)), bar: 0.0}} }
    gui label (clock ($minutes * 60)) --id left --size h1
    | gui progress --id bar --value 0
    | gui slider --id minutes --min 1 --max 90 --value $minutes --on-change $reset
    | gui label --from minutes {|m| $"($m) minutes" } --muted
    | gui row [
        (gui switch Running --id running)
        (gui button Reset --id reset $reset)
    ]
    | show Timer $term $events --size [380 300] --refresh 1sec $tick
}

# `git status` as rows: the two status letters and the path.
def git-rows [repo: path] {
    ^git -C $repo status --porcelain=v1 --untracked-files=all
    | lines
    | each {|l| {status: ($l | str substring 0..1), file: ($l | str substring 3..)} }
}

# What `git diff` says about one file, staged and unstaged, or the whole
# file when git doesn't track it yet.
def git-diff [repo: path, row: record] {
    if $row.status == '??' {
        return (open --raw ($repo | path join $row.file) | decode utf-8)
    }
    let staged = ^git -C $repo diff --cached -- $row.file
    let unstaged = ^git -C $repo diff -- $row.file
    [$staged $unstaged] | where $it != '' | str join (char nl)
}

# Stage and unstage files with their diffs beside them. Returns the ticked
# rows when you press Done.
export def "demo git" [
    repo: path = .
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let repo = $repo | path expand
    if (^git -C $repo rev-parse --is-inside-work-tree | complete | get exit_code) != 0 {
        error make {msg: $"($repo) isn't in a git repository"}
    }
    let run_on_ticked = {|s, verb: string, args: list|
        let files = $s.values.files.checked | get file
        if ($files | is-empty) {
            return {action: notify, message: $"Tick the files to ($verb)", level: warning}
        }
        ^git -C $repo ...$args -- ...$files
        {action: notify, message: $"($verb): ($files | length) files", level: success, values: {files: (git-rows $repo)}}
    }
    let done = git-rows $repo
    | gui split --sizes ['40%' '1fr'] [
        (gui table --id files --multi --columns [status file])
        (gui preview --from files {|row| git-diff $repo $row })
    ]
    | gui row [
        (gui button Stage --id stage --variant primary {|s| do $run_on_ticked $s stage [add] })
        (gui button Unstage --id unstage {|s| do $run_on_ticked $s unstage [restore --staged] })
        (gui button Refresh --id refresh {|| {action: update, values: {files: (git-rows $repo)}} })
        (gui button Done --id done {|| {action: submit} })
    ]
    | gui label $repo --status
    | show 'Git status' $term $events --size [1000 620]
    if $done.action == submit { $done.selected }
}

def todo-load [file: path] {
    if ($file | path exists) { open $file } else { [] }
}

def todo-save [file: path, items: list] {
    $items | to nuon | save -f $file
    $items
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
    | gui table --id tasks --data (todo-load $file) --columns [done task added] --on-submit $toggle
    | gui row [
        (gui button 'Tick off' --id toggle $toggle)
        (gui button 'Clear done' --id clear --variant danger $clear)
    ]
    | gui label $file --status
    | show 'To do' $term $events --size [640 480]
    todo-load $file
}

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
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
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
        (gui textbox --id find --label Find --focus --on-change $preview)
        (gui textbox --id replace --label 'Replace with' --on-change $preview)
        (gui switch 'Regular expression' --id regex --label Mode --on-change $preview)
    ]
    | gui table --id plan --data (rename-plan $dir '' '' false) --columns [old new change]
    | gui row [
        (gui button Rename --id rename --variant primary $apply)
        (gui button Close --id close {|| {action: quit} })
    ]
    | gui label $dir --status
    | show 'Rename files' $term $events --size [820 560]
    ls $dir | where type == file | get name | path basename
}

# One look at the machine: memory, CPU, processes, disks, network.
def dash-state [] {
    let mem = sys mem
    let cpu = sys cpu --long
    let host = sys host
    let swap_total = $mem.'swap total'
    {
        mem: ($mem.used / $mem.total)
        mem_text: $"($mem.used) of ($mem.total) in use"
        swap: (if $swap_total > 0b { $mem.'swap used' / $swap_total } else { 0.0 })
        load: $"load average ($cpu | first | get load_average)"
        cores: ($cpu | select name cpu_usage)
        procs: (ps | sort-by cpu --reverse | first 50 | select pid name cpu mem)
        disks: (sys disks | each {|d|
            let used = if $d.total > 0b { (1 - $d.free / $d.total) * 100 | math round --precision 1 } else { 0 }
            {mount: $d.mount, type: $d.type, total: $d.total, free: $d.free, 'used %': $used}
        })
        net: (sys net | select name sent recv)
        uptime: $"($host.hostname), up ($host.uptime)"
    }
}

# A system dashboard that refreshes itself: memory and CPU per core,
# processes you can filter, disks and network. Ctrl-R refreshes now,
# Ctrl-Q quits. Double-click a process to return it, as in
#   demo dashboard | get selected.pid | kill $in
export def "demo dashboard" [
    --every: duration = 2sec  # How often to refresh.
    --term                    # Draw in the terminal.
    --events: list            # Replay these gui debug events instead of showing it.
] {
    let refresh = {||
        let s = dash-state
        {
            action: update
            values: {
                mem: $s.mem, memtext: $s.mem_text, swap: $s.swap, load: $s.load
                cores: $s.cores, procs: $s.procs, disks: $s.disks, net: $s.net, uptime: $s.uptime
            }
        }
    }
    let s = dash-state
    gui menu --id menu [
        {name: View, items: [
            {name: 'Refresh now', key: ctrl-r, action: $refresh}
            '-'
            {name: Quit, key: ctrl-q, action: {|| {action: quit} }}
        ]}
    ]
    | gui tab Overview [
        (gui progress --id mem --value $s.mem --label Memory)
        (gui label $s.mem_text --id memtext --muted)
        (gui progress --id swap --value $s.swap --label Swap)
        (gui label $s.load --id load)
        (gui chart --id cores --kind bar --x name --y cpu_usage --title 'CPU use per core, %' --data $s.cores)
    ]
    | gui tab Processes [
        (gui search --id find --for [procs] --placeholder 'Filter processes')
        (gui table --id procs --data $s.procs)
    ]
    | gui tab Disks [(gui table --id disks --data $s.disks)]
    | gui tab Network [(gui table --id net --data $s.net)]
    | gui label $s.uptime --id uptime --status
    | show Dashboard $term $events --size [920 640] --refresh $every $refresh
}
