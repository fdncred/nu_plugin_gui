# `demo timer`. Load it with `use examples/timer.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

def clock [seconds: int] {
    let m = $seconds // 60 | into string | fill --alignment right --character '0' --width 2
    let s = $seconds mod 60 | into string | fill --alignment right --character '0' --width 2
    $"($m):($s)"
}

def clock-seconds [clock: string] {
    let parts = $clock | split row ':' | into int
    $parts.0 * 60 + $parts.1
}

# A countdown timer: set the minutes, press Start, get a toast at zero.
export def "demo timer" [
    minutes: int = 25
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    # The `state` label says whether it runs, and the tick reads it there.
    let tick = {|s|
        if $s.values.state != Running { return null }
        let total = $s.values.minutes * 60
        let left = (clock-seconds $s.values.left) - 1
        if $left <= 0 {
            return {
                action: notify, message: "Time's up!", level: success
                values: {state: Done, left: (clock 0), bar: 1.0}
            }
        }
        {action: update, values: {left: (clock $left), bar: (1 - $left / $total)}}
    }
    let reset = {|s| {action: update, values: {state: Stopped, left: (clock ($s.values.minutes * 60)), bar: 0.0}} }
    gui label (clock ($minutes * 60)) --id left --size h1
    | gui progress --id bar --value 0
    | gui slider --id minutes --min 1 --max 90 --value $minutes --on-change $reset
    | gui label --from minutes {|m| $"($m) minutes" } --muted
    | gui row [
        (gui button Start --id start --variant primary {|s|
            # A finished countdown starts again from the top.
            if $s.values.state == Done { do $reset $s | update values.state Running } else { {action: update, values: {state: Running}} }
        })
        (gui button Stop --id stop {|| {action: update, values: {state: Stopped}} })
        (gui button Reset --id reset $reset)
        (gui label Stopped --id state --muted)
    ]
    | show Timer $term $events --size [380 300] --refresh 1sec $tick
}
