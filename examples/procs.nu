# `demo procs`. Load it with `use examples/procs.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [procs-by]

# Processes as a chart and a table, refreshed every two seconds.
export def "demo procs" [] {
    let top = {|| procs-by mem | first 10 }
    do $top
    | gui split --vertical [
        (gui chart --kind bar --x name --y mem --title 'Memory, top 10')
        (gui table --id procs)
    ]
    | gui run --title Processes --refresh 2sec {|| do $top }
}
