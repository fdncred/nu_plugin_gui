# `demo clock`. Load it with `use examples/clock.nu *`, or every demo with
# `use examples/demos.nu *`.

# A clock and a log that grows once a second.
export def "demo clock" [] {
    gui label --id now --size h2 (date now | format date '%T')
    | gui log --id log
    | gui run --title Clock --size [420 360] --refresh 1sec {|s|
        let t = date now | format date '%T'
        {action: update, values: {now: $t, log: ($s.values.log | append $t)}}
    }
}
