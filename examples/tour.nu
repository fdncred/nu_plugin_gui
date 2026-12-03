# `demo tour`. Load it with `use examples/tour.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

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
    | show Tour false null
}
