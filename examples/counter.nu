# `demo counter`. Load it with `use examples/counter.nu *`, or every demo with
# `use examples/demos.nu *`.

# A counter: a button hook updates a label.
export def "demo counter" [] {
    gui label 0 --id count --size h1
    | gui row [
        (gui button '-1' {|s| {action: update, values: {count: (($s.values.count | into int) - 1)}} })
        (gui button '+1' --variant primary {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} })
    ]
    | gui run --title Counter --size [320 200]
}
