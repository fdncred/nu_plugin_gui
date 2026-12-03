# `demo config`. Load it with `use examples/config.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show nuon-code]

# Browse nested data, such as your config, in your `color_config` colors:
# values in the tree by type, and the preview as `nu-highlight` colors it,
# closures included.
export def "demo config" [] {
    $env.config
    | gui split --sizes ['35%' '1fr'] [
        (gui tree --id tree)
        (gui preview --line-numbers --from tree {|node| nuon-code $node | nu-highlight })
    ]
    | gui search --placeholder 'filter top-level keys'
    | show Config false null
}
