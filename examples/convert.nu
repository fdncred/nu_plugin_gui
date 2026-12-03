# `demo convert`. Load it with `use examples/convert.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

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
