# `demo env`. Load it with `use examples/env.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show nuon-code]

# A value as text: strings as they are, lists one item a line, anything else
# as NUON with closures as their source (see `nuon-code`). `code` says the
# text is Nushell, which `nu-highlight` can color.
def value-text [value: any] {
    let kind = $value | describe
    if $kind == string {
        {text: $value, code: false}
    } else if $kind == closure {
        {text: (view source $value), code: true}
    } else if ($kind | str starts-with list) {
        let lines = $value | each {|v|
            try { $v | into string } catch { nuon-code $v }
        }
        {text: ($lines | str join (char nl)), code: false}
    } else {
        try {
            {text: (nuon-code $value), code: true}
        } catch {
            {text: $kind, code: false}
        }
    }
}

# `value` for a preview: its text, colored by `nu-highlight` when it is code.
def value-view [value: any]: nothing -> string {
    let shown = value-text $value
    if $shown.code { $shown.text | nu-highlight } else { $shown.text }
}

# Browse environment variables: filter, open a value as a tree (records
# such as `config` key by key), read the part you pick, return a variable.
#
#   demo env | get value
export def "demo env" [
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let done = $env
    | transpose name value
    | each {|v|
        let shown = value-text $v.value
        {name: $v.name, value: $shown.text, raw: $v.value}
    }
    | sort-by name
    | gui search --id find --for [vars] --columns [name value] --placeholder 'Filter names and values' --focus
    | gui split --sizes ['45%' '1fr'] [
        (gui table --id vars --columns [name value])
        (gui split --vertical --sizes ['45%' '1fr'] [
            (gui tree --id tree --from vars {|v| $v.raw })
            (gui preview --from tree {|node| value-view $node })
        ])
    ]
    | gui label 'Double-click or Enter returns a variable' --status
    | show Environment $term $events --size [960 600]
    if $done.action == submit { $done.selected | select name value }
}
