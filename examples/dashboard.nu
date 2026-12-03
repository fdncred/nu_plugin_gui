# `demo dashboard`. Load it with `use examples/dashboard.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show procs-by]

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
        procs: (procs-by cpu)
        disks: (sys disks | each {|d|
            let used = if $d.total > 0b { (1 - $d.free / $d.total) * 100 | math round --precision 1 } else { 0 }
            {mount: $d.mount, type: $d.type, total: $d.total, free: $d.free, 'used %': $used}
        })
        net: (sys net | select name sent recv)
        uptime: $"($host.hostname), up ($host.uptime)"
    }
}

# How many CPU readings the dashboard's chart averages.
const DASH_READINGS = 5

# Each core's mean use over the readings kept. One reading samples a fifth
# of a second, so on its own it shows a core that happened to idle then as
# 0%.
def cores-mean [readings: list] {
    $readings | flatten | group-by name --to-table | each {|core|
        {name: $core.name, cpu_usage: ($core.items.cpu_usage | math avg | math round --precision 1)}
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
    let s = dash-state
    let first = [$s.cores]
    let refresh = {|state|
        let s = dash-state
        let readings = $state.vars.readings? | default $first | append [$s.cores] | last $DASH_READINGS
        {
            action: update
            values: {
                mem: $s.mem, memtext: $s.mem_text, swap: $s.swap, load: $s.load
                cores: (cores-mean $readings), procs: $s.procs, disks: $s.disks, net: $s.net
                uptime: $s.uptime
            }
            vars: {readings: $readings}
        }
    }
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
        (gui chart --id cores --kind bar --x name --y cpu_usage --title $'CPU use per core, %, mean of the last ($DASH_READINGS) readings' --data $s.cores)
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
