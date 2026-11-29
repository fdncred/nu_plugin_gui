# Checks the utilities in demos.nu without opening a window: each one
# replays `gui debug` events, and the test checks what it returns or what
# it did to the files. A hook that fails makes its demo fail.
#
#   nu --plugin-config target/no-plugins.msgpackz --plugins '[target/release/nu_plugin_gui]' examples/test-demos.nu
#
# `--plugins` doesn't replace a `gui` plugin already added with `plugin add`:
# Nushell keeps loading that one. `--plugin-config` names a registry file
# that isn't there, so only this build loads.

use std/assert
use demos.nu *

# A fresh temporary folder.
def scratch [] {
    mktemp --directory --tmpdir 'gui-demo-XXXXXX' | path expand
}

def "test confirm" [] {
    assert equal (demo confirm 'Sure?' --events [{click: yes}]) true
    assert equal (demo confirm 'Sure?' --events [{click: no}]) false
    assert equal (demo confirm 'Sure?' --events [{key: escape}]) false
    assert equal (demo confirm 'Sure?' --events []) false
}

def "test pick" [] {
    let rows = [[n]; [alpha] [beta] [gamma]]
    assert equal ($rows | demo pick --events [{select: rows, index: 1} {click: ok}]) {n: beta}
    assert equal ($rows | demo pick --events [{select: rows, index: 2} {submit: rows}]) {n: gamma}
    let ticked = $rows | demo pick --multi --events [{check: rows, index: 0} {check: rows, index: 2} {click: ok}]
    assert equal $ticked [[n]; [alpha] [gamma]]
    assert equal ($rows | demo pick --events [{change: find, value: gamma} {click: ok}]) {n: gamma}
    assert equal ($rows | demo pick --events [{change: find, value: gamma} {click: cancel}]) null
}

def "test convert" [] {
    assert equal (demo convert --events []) 1GB
    let size = demo convert --events [{change: amount, value: '2.5'} {select: unit, index: 5}]
    assert equal $size 2560B
    assert equal (demo convert --events [{change: amount, value: 'lots'}]) null
}

def "test env" [] {
    let index = $env | columns | sort | enumerate | where item == HOME | get 0.index
    let picked = demo env --events [{change: find, value: HOME} {select: vars, index: $index} {submit: vars}]
    assert equal $picked {name: HOME, value: $env.HOME}

    # A closure shows its source, as `to json --serialize` writes it. Its
    # name sorts first, so it heads any list it is in.
    $env.AAA_GUI_TEST_HOOK = {|x| $x + 1 }
    let index = $env | columns | sort | enumerate | where item == AAA_GUI_TEST_HOOK | get 0.index
    let picked = demo env --events [{change: find, value: AAA_GUI} {select: vars, index: $index} {submit: vars}]
    assert equal $picked.value '{|x| $x + 1 }'

    # The search looks at the shown columns only.
    $env.GUI_TEST_TRUTH = 'truthy'
    let picked = demo env --events [{change: find, value: tru} {submit: vars}]
    assert ($"($picked.name) ($picked.value)" | str contains --ignore-case tru)

    # A record's closures read as code, not quoted strings. Its tree and the
    # preview of the node picked in it run too: `show` fails on their errors.
    $env.AAA_GUI_TEST_RECORD = {on: {|x| $x }, n: 1}
    let index = $env | columns | sort | enumerate | where item == AAA_GUI_TEST_RECORD | get 0.index
    let picked = demo env --events [{change: find, value: AAA_GUI_TEST_REC} {select: vars, index: $index} {submit: vars}]
    assert ($picked.value | str contains 'on: {|x| $x }')
}

def "test regex" [] {
    let pattern = '(?<user>\w+)@(?<host>[\w.]+)'
    assert equal ('mail ada@x.org' | demo regex $pattern --events [{submit: pattern}]) $pattern
    # A bad pattern is shown as invalid, not a failed hook. Double-clicking the
    # third reference row, `\b`, adds it to the pattern.
    let typed = [
        {change: pattern, value: '(a'}
        {change: pattern, value: '\d+'}
        {select: reference, index: 2}
        {submit: reference}
        {key: ctrl-q}
    ]
    assert equal ('x1 y22' | demo regex --events $typed) '\d+\b'
}

def "test disk" [] {
    let dir = scratch
    mkdir ($dir | path join big)
    1..20000 | each { 'some text' } | str join (char nl) | save ($dir | path join big notes.txt)
    'tiny' | save ($dir | path join small.txt)
    let into = demo disk $dir --events [{select: items, index: 0} {submit: items}]
    assert equal $into ($dir | path join big)
    let back = demo disk $dir --events [{select: items, index: 0} {submit: items} {click: up}]
    assert equal $back $dir
    # A file says what it is and goes nowhere.
    assert equal (demo disk $dir --events [{select: items, index: 1} {submit: items}]) $dir
    rm --trash --recursive $dir
}

def "test timer" [] {
    let two = demo timer 1 --events [{click: start} {refresh: true} {refresh: true}]
    assert equal $two.values.left '00:58'
    assert equal $two.values.state Running
    let stopped = demo timer 1 --events [{click: start} {refresh: true} {click: stop} {refresh: true}]
    assert equal $stopped.values.left '00:59'
    assert equal $stopped.values.state Stopped
    let reset = demo timer 1 --events [{click: start} {refresh: true} {click: reset}]
    assert equal $reset.values.left '01:00'
    assert equal $reset.values.state Stopped
    let longer = demo timer 1 --events [{change: minutes, value: 5}]
    assert equal $longer.values.left '05:00'
    let ticks = 1..60 | each { {refresh: true} }
    let done = demo timer 1 --events ([{click: start}] | append $ticks)
    assert equal $done.values.left '00:00'
    assert equal $done.values.state Done
    assert equal ($done.notices | where level == success | get message) ["Time's up!"]
    # Start after the end counts down from the top again.
    let again = demo timer 1 --events ([{click: start}] | append $ticks | append [{click: start} {refresh: true}])
    assert equal $again.values.left '00:59'
}

def "test git" [] {
    let repo = scratch
    ^git -C $repo init --quiet
    ^git -C $repo config user.email demo@example.com
    ^git -C $repo config user.name Demo
    'one' | save ($repo | path join a.txt)
    ^git -C $repo add a.txt
    ^git -C $repo commit --quiet -m first
    'two' | save -f ($repo | path join a.txt)
    'new' | save ($repo | path join b.txt)
    demo git $repo --events [{check: files, index: 0} {check: files, index: 1} {click: stage}]
    assert equal (^git -C $repo status --porcelain | lines) ['M  a.txt' 'A  b.txt']
    demo git $repo --events [{check: files, index: 0} {click: unstage}]
    assert equal (^git -C $repo status --porcelain | lines) [' M a.txt' 'A  b.txt']
    let picked = demo git $repo --events [{check: files, index: 1} {click: done}]
    assert equal $picked [{status: 'A ', file: b.txt}]
    rm --trash --recursive $repo
    let outside = scratch
    assert error { demo git $outside --events [] }
    rm --trash --recursive $outside
}

def "test todo" [] {
    let dir = scratch
    let file = $dir | path join todo.nuon
    let items = demo todo $file --events [
        {change: task, value: 'buy milk'} {submit: task}
        {change: task, value: 'call mom'} {click: add}
        {select: tasks, index: 0} {click: toggle}
    ]
    assert equal ($items | select done task) [[done task]; [true 'buy milk'] [false 'call mom']]
    assert equal (open $file | length) 2
    let left = demo todo $file --events [{click: clear}]
    assert equal ($left | get task) ['call mom']
    # Ticking off in an empty list does nothing.
    assert equal (demo todo ($dir | path join empty.nuon) --events [{click: toggle}]) []
    rm --trash --recursive $dir
}

def "test rename" [] {
    let dir = scratch
    for name in [IMG_1.jpg IMG_2.jpg notes.txt] { 'x' | save ($dir | path join $name) }
    let plain = demo rename $dir --events [
        {change: find, value: 'IMG_'} {change: replace, value: 'photo-'} {click: rename}
    ]
    assert equal ($plain | sort) [notes.txt photo-1.jpg photo-2.jpg]
    let regex = demo rename $dir --events [
        {change: regex, value: true} {change: find, value: '^photo-(\d)'}
        {change: replace, value: 'pic$1'} {click: rename}
    ]
    assert equal ($regex | sort) [notes.txt pic1.jpg pic2.jpg]
    # Two files that would get the same name are left alone.
    let clash = demo rename $dir --events [
        {change: regex, value: true} {change: find, value: '\d'} {click: rename}
    ]
    assert equal ($clash | sort) [notes.txt pic1.jpg pic2.jpg]
    rm --trash --recursive $dir
}

def "test theme" [] {
    let dark = demo theme --events [{change: dark, value: true}]
    assert equal $dark.theme dark
    let light = demo theme --dark --events [{change: dark, value: false}]
    assert equal $light.theme light
    assert equal (demo theme --events [{change: dark, value: true} {change: dark, value: false}] | get theme) light
    assert equal (demo theme --events [{click: primary}] | get notices.0.message) 'Primary pressed'
}

def "test dashboard" [] {
    let state = demo dashboard --events [
        {refresh: true} {key: ctrl-r} {menu: menu, path: [View 'Refresh now']} {page: tab-0, index: 1}
    ]
    assert ($state.values.mem > 0 and $state.values.mem < 1)
    assert ($state.values.uptime | str contains ', up ')
    assert ($state.values.load | str starts-with 'load average')
    assert equal (demo dashboard --events [{key: ctrl-q}] | get action) quit
}

def main [] {
    let tests = [confirm pick convert env regex disk timer git todo rename theme dashboard]
    mut failed = []
    for name in $tests {
        let started = date now
        let ok = try {
            match $name {
                confirm => { test confirm }
                pick => { test pick }
                convert => { test convert }
                env => { test env }
                regex => { test regex }
                disk => { test disk }
                timer => { test timer }
                git => { test git }
                todo => { test todo }
                rename => { test rename }
                theme => { test theme }
                dashboard => { test dashboard }
            }
            true
        } catch {|err|
            print $"FAIL  ($name): ($err.msg)"
            false
        }
        if $ok {
            print $"ok    ($name) (((date now) - $started) | format duration ms)"
        } else {
            $failed = ($failed | append $name)
        }
    }
    if ($failed | is-not-empty) {
        error make {msg: $"failed: ($failed | str join ', ')"}
    }
    print $"all ($tests | length) demos passed"
}
