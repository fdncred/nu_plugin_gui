# Demos for nu_plugin_gui. Load them with `use examples/demos.nu *`, then
# run `demo files`, `demo form` and so on. Each returns what `gui run` returns.

# A file browser: pick a file, see it beside the list.
export def "demo files" [dir: path = .] {
    # `ls $dir` would give full paths; inside the directory the names stay
    # short, and the preview reads them relative to it.
    cd $dir
    ls
    | sort-by type name
    | gui split --sizes ['40%' '1fr'] [
        (gui table --columns [name type size])
        (gui preview --line-numbers)
    ]
    | gui label --status (tilde $env.PWD)
    | show Files false null
}

# A sign-in form. Submit returns every field's value.
export def "demo form" [] {
    gui label 'Sign in' --size h2
    | gui form [
        (gui textbox --id name --label Name --placeholder 'Ada Lovelace')
        (gui textbox --id pass --label Password --password)
        (gui select [admin user guest] --id role --label Role --selected 1)
    ]
    | gui checkbox 'Remember me' --id remember
    | gui row [
        (gui button 'Sign in' --variant primary {|s|
            if ($s.values.name | is-empty) {
                {action: notify, message: 'Name is empty', level: warning}
            } else {
                {action: submit}
            }
        })
        (gui button Cancel {|| {action: quit} })
    ]
    | show 'Sign in' false null
    | get values
}

# A counter: a button hook updates a label.
export def "demo counter" [] {
    gui label 0 --id count --size h1
    | gui row [
        (gui button '-1' {|s| {action: update, values: {count: (($s.values.count | into int) - 1)}} })
        (gui button '+1' --variant primary {|s| {action: update, values: {count: (($s.values.count | into int) + 1)}} })
    ]
    | gui run --title Counter --size [320 200]
}

# A clock and a log that grows once a second.
export def "demo clock" [] {
    gui label --id now --size h2 (date now | format date '%T')
    | gui log --id log
    | gui run --title Clock --size [420 360] --refresh 1sec {|s|
        let t = date now | format date '%T'
        {action: update, values: {now: $t, log: ($s.values.log | append $t)}}
    }
}

# Every process, the biggest `column` (cpu or mem) first. `ps` can't read the
# CPU and memory of some processes, such as another user's, and gives null;
# those go last, with blank cells.
def procs-by [column: string] {
    let all = ps | select pid name cpu mem
    let known = $all
    | where cpu != null
    | sort-by ([$column] | into cell-path) --reverse
    | update cpu { math round --precision 1 }
    $known ++ ($all | where cpu == null)
}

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

# ---------------------------------------------------------------------------
# Utilities, from a one-line question to a system dashboard. Each takes
# --term to draw in the terminal, and --events to replay `gui debug` events
# with no window at all, which is how test-demos.nu checks them.
# ---------------------------------------------------------------------------

# Show a utility's GUI: in a window, in the terminal, or, with `events`,
# replayed by `gui debug`. Returns what `gui run` or `gui debug` returns.
# `$env.GUI_DEMO_SNAPSHOT = {path: x.png, theme?: light, size?: [880 544]}`
# saves the window to that PNG, in that theme and size, and closes it. The
# README's screenshots are drawn that way.
def show [
    title: string
    term: bool
    events: any
    --size: any
    --theme: any
    --refresh: any
    hook?: closure
] {
    let gui = $in
    if $events != null {
        let state = if $hook == null {
            $gui | gui debug --events $events
        } else {
            $gui | gui debug --events $events $hook
        }
        # A hook that fails shows a red toast in a window, and a closure that
        # fails shows its error in its widget; here both are errors.
        let failed = $state.notices | where level == error
        if ($failed | is-not-empty) {
            error make {msg: $"($title): a hook failed: ($failed.0.message)"}
        }
        let broken = widget-errors $state.widgets
        if ($broken | is-not-empty) {
            error make {msg: $"($title): ($broken | str join '; ')"}
        }
        $state
    } else {
        # A flag given null is left out, but a closure argument can't be.
        let shot = $env.GUI_DEMO_SNAPSHOT?
        let size = $shot.size? | default $size
        let theme = $shot.theme? | default $theme
        if $hook == null {
            $gui | gui run --title $title --term=$term --size=$size --snapshot=$shot.path? --theme=$theme
        } else {
            $gui
            | gui run --title $title --term=$term --size=$size --snapshot=$shot.path? --theme=$theme --refresh=$refresh $hook
        }
    }
}

# `path` with the home directory written `~`, for a label.
def tilde [path: string] {
    let home = $nu.home-dir
    # A folder beside home whose name starts the same (`/Users/me-old`) is
    # not under it, so only home itself and paths below it shorten.
    if $path == $home {
        '~'
    } else if ($path | str starts-with ($home + (char psep))) {
        '~' + ($path | str substring ($home | str length)..)
    } else {
        $path
    }
}

# The errors widgets show in a `gui debug` record, children included.
def widget-errors [widgets: list] {
    mut errors = []
    for w in $widgets {
        if ($w.error? != null) {
            $errors = ($errors | append $"($w.id): ($w.error)")
        }
        $errors = ($errors | append (widget-errors ($w.children? | default [])))
    }
    $errors
}

# Ask a yes-or-no question. True for yes; false for no, Escape or closing.
#
#   if (demo confirm 'Delete the build folder?') { rm --trash --recursive target }
export def "demo confirm" [
    message: string
    --yes: string = 'Yes'
    --no: string = 'No'
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
]: nothing -> bool {
    gui label $message --size large
    | gui row [
        (gui button $yes --id yes --variant primary {|| {action: submit, selected: true} })
        (gui button $no --id no {|| {action: submit, selected: false} })
    ]
    | gui bind escape {|| {action: quit} }
    | show Confirm $term $events --size [420 150]
    | $in.selected == true
}

# Pick from what's piped in, with a search box. Returns the picked row, the
# ticked rows with --multi, or nothing when cancelled.
#
#   ls | demo pick | get name
#   ps | demo pick --multi | each { kill $in.pid }
export def "demo pick" [
    --title: string = 'Pick'
    --multi         # Tick several rows.
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let done = $in
    | gui search --id find --for [rows] --placeholder 'Type to filter' --focus
    | gui table --id rows --multi=$multi
    | gui row [
        (gui button OK --id ok --variant primary {|| {action: submit} })
        (gui button Cancel --id cancel {|| {action: quit} })
    ]
    | show $title $term $events --size [640 480]
    if $done.action == submit { $done.selected }
}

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

# Every closure in `value`, records and lists searched, in the order
# `to nuon` writes them.
def closures-in [value: any]: nothing -> list {
    let kind = $value | describe
    if $kind == closure {
        [$value]
    } else if ($kind | str starts-with record) {
        $value | values | each {|v| closures-in $v } | flatten
    } else if ($kind | str starts-with list) or ($kind | str starts-with table) {
        $value | each {|v| closures-in $v } | flatten
    } else {
        []
    }
}

# `value` as NUON with each closure written as its source, not as the quoted
# string `to nuon --serialize` makes of it, so `nu-highlight` colors closures
# as code. Each closure's quoted form is swapped for its source in turn.
def nuon-code [value: any]: nothing -> string {
    let nuon = $value | to nuon --indent 2 --serialize
    closures-in $value | reduce --fold $nuon {|closure, text|
        $text | str replace ($closure | to nuon --serialize) (view source $closure)
    }
}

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

# `explore regex`'s quick reference: a pattern, what it matches, and what
# adding it puts in the pattern box.
const REGEX_REFERENCE = [[category syntax description insert];
    ["Anchors" "^" "Start of string/line" "^"]
    ["Anchors" "$" "End of string/line" "$"]
    ["Anchors" "\\b" "Word boundary" "\\b"]
    ["Anchors" "\\B" "Not a word boundary" "\\B"]
    ["Anchors" "\\A" "Start of string only" "\\A"]
    ["Anchors" "\\z" "End of string only" "\\z"]
    ["Anchors" "\\Z" "End before trailing newlines" "\\Z"]
    ["Anchors" "\\G" "Where previous match ended" "\\G"]
    ["Character Classes" "." "Any character except newline" "."]
    ["Character Classes" "\\O" "Any character including newline" "\\O"]
    ["Character Classes" "\\d" "Digit [0-9]" "\\d"]
    ["Character Classes" "\\D" "Not a digit [^0-9]" "\\D"]
    ["Character Classes" "\\w" "Word character [a-zA-Z0-9_]" "\\w"]
    ["Character Classes" "\\W" "Not a word character" "\\W"]
    ["Character Classes" "\\s" "Whitespace character" "\\s"]
    ["Character Classes" "\\S" "Not a whitespace character" "\\S"]
    ["Character Classes" "\\h" "Hex digit [0-9A-Fa-f]" "\\h"]
    ["Character Classes" "\\H" "Not a hex digit" "\\H"]
    ["Character Classes" "[abc]" "Any of a, b, or c" "[abc]"]
    ["Character Classes" "[^abc]" "Not a, b, or c" "[^abc]"]
    ["Character Classes" "[a-z]" "Character range a-z" "[a-z]"]
    ["Character Classes" "[A-Z]" "Character range A-Z" "[A-Z]"]
    ["Character Classes" "[0-9]" "Character range 0-9" "[0-9]"]
    ["Quantifiers" "*" "0 or more (greedy)" "*"]
    ["Quantifiers" "+" "1 or more (greedy)" "+"]
    ["Quantifiers" "?" "0 or 1 (greedy)" "?"]
    ["Quantifiers" "{n}" "Exactly n times" "{1}"]
    ["Quantifiers" "{n,}" "n or more times" "{1,}"]
    ["Quantifiers" "{n,m}" "Between n and m times" "{1,3}"]
    ["Quantifiers" "*?" "0 or more (lazy)" "*?"]
    ["Quantifiers" "+?" "1 or more (lazy)" "+?"]
    ["Quantifiers" "??" "0 or 1 (lazy)" "??"]
    ["Quantifiers" "{n,m}?" "Between n and m (lazy)" "{1,3}?"]
    ["Groups & Capturing" "(...)" "Capturing group" "()"]
    ["Groups & Capturing" "(?:...)" "Non-capturing group" "(?:)"]
    ["Groups & Capturing" "(?<name>...)" "Named capturing group" "(?<name>)"]
    ["Groups & Capturing" "(?P<name>...)" "Named group (Python style)" "(?P<name>)"]
    ["Groups & Capturing" "(?>...)" "Atomic group (no backtrack)" "(?>)"]
    ["Groups & Capturing" "\\1" "Backreference to group 1" "\\1"]
    ["Groups & Capturing" "\\k<name>" "Backreference to named group" "\\k<name>"]
    ["Groups & Capturing" "(?P=name)" "Named backref (Python style)" "(?P=name)"]
    ["Groups & Capturing" "a|b" "Match a or b (alternation)" "|"]
    ["Lookaround" "(?=...)" "Positive lookahead" "(?=)"]
    ["Lookaround" "(?!...)" "Negative lookahead" "(?!)"]
    ["Lookaround" "(?<=...)" "Positive lookbehind" "(?<=)"]
    ["Lookaround" "(?<!...)" "Negative lookbehind" "(?<!)"]
    ["Conditionals" "(?(1)yes|no)" "If group 1 matched" "(?(1)|)"]
    ["Conditionals" "(?(<n>)yes|no)" "If named group matched" "(?(<name>)|)"]
    ["Special" "\\K" "Reset match start" "\\K"]
    ["Special" "\\e" "Escape character (\\x1B)" "\\e"]
    ["Escape Sequences" "\\n" "Newline" "\\n"]
    ["Escape Sequences" "\\r" "Carriage return" "\\r"]
    ["Escape Sequences" "\\t" "Tab" "\\t"]
    ["Escape Sequences" "\\xHH" "Hex character code" "\\x00"]
    ["Escape Sequences" "\\u{HHHH}" "Unicode code point" "\\u{0000}"]
    ["Escape Sequences" "\\\\" "Literal backslash" "\\\\"]
    ["Escape Sequences" "\\." "Literal dot" "\\."]
    ["Escape Sequences" "\\*" "Literal asterisk" "\\*"]
    ["Escape Sequences" "\\+" "Literal plus" "\\+"]
    ["Escape Sequences" "\\?" "Literal question mark" "\\?"]
    ["Escape Sequences" "\\^" "Literal caret" "\\^"]
    ["Escape Sequences" "\\$" "Literal dollar" "\\$"]
    ["Escape Sequences" "\\[" "Literal bracket" "\\["]
    ["Escape Sequences" "\\(" "Literal parenthesis" "\\("]
    ["Escape Sequences" "\\{" "Literal brace" "\\{"]
    ["Escape Sequences" "\\|" "Literal pipe" "\\|"]
    ["Flags/Modifiers" "(?i)" "Case insensitive" "(?i)"]
    ["Flags/Modifiers" "(?m)" "Multiline (^ $ match lines)" "(?m)"]
    ["Flags/Modifiers" "(?s)" "Dotall (. matches newlines)" "(?s)"]
    ["Flags/Modifiers" "(?x)" "Extended (ignore whitespace)" "(?x)"]
    ["Flags/Modifiers" "(?-i)" "Disable case insensitive" "(?-i)"]
    ["Flags/Modifiers" "(?im)" "Multiple flags" "(?im)"]
    ["Flags/Modifiers" "(?i:...)" "Flags for group only" "(?i:)"]
    ["Common Patterns" "\\d+" "One or more digits" "\\d+"]
    ["Common Patterns" "\\w+" "One or more word chars" "\\w+"]
    ["Common Patterns" "\\S+" "One or more non-whitespace" "\\S+"]
    ["Common Patterns" ".*" "Any characters (greedy)" ".*"]
    ["Common Patterns" ".*?" "Any characters (lazy)" ".*?"]
    ["Common Patterns" "^.*$" "Entire line" "^.*$"]
    ["Common Patterns" "(\\w+) \\1" "Repeated word" "(\\w+) \\1"]
    ["Common Patterns" "(?<!\\S)" "Start of word (lookbehind)" "(?<!\\S)"]
    ["Common Patterns" "(?!\\S)" "End of word (lookahead)" "(?!\\S)"]
]

# Text to try a pattern on when none is piped in.
const REGEX_SAMPLE = 'Ada Lovelace <ada@analytical.engine> born 1815-12-10
Grace Hopper <grace@navy.mil> born 1906-12-09
Alan Turing <alan@bletchley.park> born 1912-06-23
Call 555-0100 or 555-0199 before 2026-12-31.'

# `explore regex`'s colors for the whole match and then each capture group,
# as SGR codes: dark text on the light backgrounds, white on the dark ones.
const REGEX_COLORS = ['30;104' '30;102' '30;101' '30;103' '97;44' '30;42' '97;41' '30;43' '97;45']

# `text` in the color of capture group `group`; 0 is the whole match.
def regex-color [group: int, text: string] {
    if $text == '' { return '' }
    let code = $REGEX_COLORS | get ($group mod ($REGEX_COLORS | length))
    $"\e[($code)m($text)\e[0m"
}

# One match lit up: group 0's color under all of it and each capture group
# in its own. `groups` holds the groups' texts in order. Nushell has no
# command that gives a group's offset, so each is found by its text after
# the group before it; a group nested in that one is left in its color.
def regex-light [text: string, groups: list] {
    mut lit = ''
    mut at = 0
    for group in ($groups | enumerate) {
        # A group the match didn't use is null.
        if ($group.item | is-empty) { continue }
        let rest = $text | str substring --grapheme-clusters $at..
        let found = $rest | str index-of --grapheme-clusters $group.item
        if $found < 0 { continue }
        let start = $at + $found
        $lit += (regex-color 0 ($text | str substring --grapheme-clusters $at..<$start))
        $lit += (regex-color ($group.index + 1) $group.item)
        $at = $start + ($group.item | str length --grapheme-clusters)
    }
    $lit + (regex-color 0 ($text | str substring --grapheme-clusters $at..))
}

# What `demo regex` shows for `pattern` over `sample`: the sample with each
# match lit up, a row per match and capture group, and a status line. The
# matches are cut out with `str replace --regex`, which leaves the pattern
# as it is, backreferences and all.
def regex-view [pattern: string, sample: string] {
    if $pattern == '' {
        return {lit: $sample, groups: [], status: 'Type a pattern'}
    }
    let parsed = try {
        {rows: ($sample | parse --regex $pattern)}
    } catch {|err|
        let why = $err.details.labels.0?.text? | default $err.msg
        {error: ($why | str replace --regex '^.*\((.*)\)$' '$1')}
    }
    if 'error' in $parsed {
        return {lit: $sample, groups: [], status: $"(ansi red)invalid(ansi reset)  ($parsed.error)"}
    }
    # Each match between two characters sample text doesn't hold.
    let pieces = $sample | str replace --all --regex $pattern "\u{1}${0}\u{2}" | split row "\u{1}"
    let found = $pieces | skip 1 | each { split row "\u{2}" } | enumerate | each {|m|
        let groups = $parsed.rows | get --optional $m.index | default {}
        {n: ($m.index + 1), text: $m.item.0, after: ($m.item | skip 1 | str join "\u{2}"), groups: $groups}
    }
    let lit = $found | each {|m| (regex-light $m.text ($m.groups | values)) + $m.after }
    let rows = $found | each {|m|
        let groups = $m.groups
        | transpose group text
        | where text != null
        | each {|g| {'match': $m.n, group: $g.group, text: $g.text} }
        $groups | prepend {'match': $m.n, group: 'whole match', text: $m.text}
    }
    let count = match ($found | length) {
        0 => $"(ansi yellow)no matches(ansi reset)"
        1 => '1 match'
        $n => $"($n) matches"
    }
    {
        lit: ($lit | prepend $pieces.0 | str join)
        groups: ($rows | flatten)
        status: $"(ansi green)valid(ansi reset)  ($count)"
    }
}

# Build a regular expression against sample text, as `explore regex` does:
# matches light up as you type, each capture group in a color of its own,
# and the quick reference adds a pattern you double-click. F1 switches to
# the reference and back, F2 shows the keys, and Enter in the pattern or
# Ctrl-Q returns the pattern.
#
#   open --raw Cargo.toml | demo regex
export def "demo regex" [
    pattern: string = ''  # A pattern to start with.
    --term                # Draw in the terminal.
    --events: list        # Replay these gui debug events instead of showing it.
] {
    let sample = $in | default $REGEX_SAMPLE
    let view = regex-view $pattern $sample
    let update = {|s| {action: update, values: (regex-view $s.values.pattern $s.values.sample)} }
    let insert = {|s|
        let pattern = $s.values.pattern + $s.values.reference.row.insert
        {action: update, values: ({pattern: $pattern} | merge (regex-view $pattern $s.values.sample))}
    }
    let keys = 'Tab moves between the boxes. F1 shows the quick reference or the matches. Double-click a reference row to add it to the pattern. Enter in the pattern or Ctrl-Q returns it.'
    let done = gui textbox --id pattern --value $pattern --focus --on-change $update --placeholder 'A regular expression, such as (?<user>\w+)@(?<host>[\w.]+)'
    | gui label $view.status --id status
    | gui tab Matches --id matches [
        (gui split --vertical --sizes ['35%' '1fr'] [
            (gui textbox --id sample --value $sample --rows 6 --on-change $update)
            (gui split --sizes ['62%' '1fr'] [
                (gui preview --id lit --data $view.lit --line-numbers)
                (gui table --id groups --data $view.groups --columns ['match' group text])
            ])
        ])
    ]
    | gui tab 'Quick reference' --id quick-ref [
        (gui search --id find --for [reference] --placeholder 'Filter the reference')
        (gui table --id reference --data $REGEX_REFERENCE --columns [category syntax description] --on-submit $insert)
    ]
    | gui bind f1 {|s| {action: update, values: {(if $s.page == 0 { 'quick-ref' } else { 'matches' }): true}} }
    | gui bind f2 {|| {action: notify, message: $keys, level: info} }
    | gui bind ctrl-q {|s| {action: submit, selected: $s.values.pattern} }
    | gui label 'F1 quick reference  ·  F2 keys  ·  Enter or Ctrl-Q returns the pattern' --status
    | show 'Regex Explorer' $term $events --size [1000 700]
    if $done.action == submit { $done.selected }
}

# A block's compiled code as rows for `demo ir`'s table, from `view ir`.
# Each row also carries what hooks need: the instruction itself, its span,
# and its block's id, span and last index.
def ir-rows [target: any, --decl-id]: nothing -> list<record> {
    let ir = view ir --json --decl-id=$decl_id $target | from json
    let last = ($ir.formatted_instructions | length) - 1
    $ir.formatted_instructions | enumerate | each {|f|
        # `view ir` pads the name into a column; the table lines it up.
        let text = $f.item | parse --regex '^(?<op>\S+)\s*(?<args>.*)$' | first
        {
            '#': $f.index
            instruction: $text.op
            arguments: $text.args
            comment: ($ir.ir_block.comments | get $f.index)
            inst: ($ir.ir_block.instructions | get $f.index)
            span: ($ir.ir_block.spans | get $f.index)
            block: $ir.block_id
            block_span: $ir.span
            last: $last
        }
    }
}

# Where an instruction leads, as `explore ir`'s `]` follows it: a call goes
# into the command's block, a block or closure literal into that block, and
# a branch to its target in this block. Null when it leads nowhere.
def ir-target [inst: any]: nothing -> any {
    # Variants without fields, such as PopErrorHandler, come as bare strings.
    if ($inst | describe) == string { return null }
    let name = $inst | columns | first
    let fields = $inst | get $name
    match $name {
        Call => {kind: decl, id: $fields.decl_id}
        LoadLiteral => {
            let lit = $fields.lit
            if ($lit | describe) == string { return null }
            let kind = $lit | columns | first
            if $kind in [Block Closure RowCondition] { {kind: block, id: ($lit | get $kind)} }
        }
        _ => {
            # Every branch names its target `index`, except Iterate's `end_index`.
            let index = $fields.index? | default $fields.end_index?
            if $index != null { {kind: index, id: $index} }
        }
    }
}

# The part of `colored`, some text as nu-highlight colors it, that is that
# text's bytes `from` to `to`, end excluded. nu-highlight resets after every
# token, so each color code alone says how the text after it looks.
def ansi-slice [colored: string, from: int, to: int]: nothing -> string {
    let runs = $colored | split row "\e[" | enumerate | each {|piece|
        if $piece.index == 0 { return {code: '', text: $piece.item} }
        let m = $piece.item | str index-of m
        {code: $"\e[($piece.item | str substring ..$m)", text: ($piece.item | str substring ($m + 1)..)}
    }
    # Where each run starts in the plain text. `generate` carries the sum
    # from run to run; appending to a list in a loop copies it every time.
    let count = $runs | length
    let starts = generate {|at|
        if $at.run < $count {
            let next = $at.byte + ($runs | get $at.run | get text | str length)
            {out: $at.byte, next: {run: ($at.run + 1), byte: $next}}
        }
    } {run: 0, byte: 0}
    $runs | zip $starts | each {|pair|
        let run = $pair.0
        let start = $pair.1
        let end = $start + ($run.text | str length)
        if $end > $from and $start < $to {
            let cut = $run.text | str substring (([$from $start] | math max) - $start)..<(([$to $end] | math min) - $start)
            $"($run.code)($cut)"
        }
    } | str join | $in + "\e[0m"
}

# A row's block source as nu-highlight colors it. The whole file the block
# is in gets colored, so the parameters and variables defined around the
# block are known; colored alone, they would show as errors.
def ir-code [row: record]: nothing -> string {
    let block = $row.block_span
    if $block == null { return '' }
    let file = view files | where start <= $block.start and end >= $block.end
    if ($file | is-empty) { return (view span $block.start $block.end | nu-highlight) }
    let file = $file | first
    ansi-slice (view span $file.start $file.end | nu-highlight) ($block.start - $file.start) ($block.end - $file.start)
}

# A row's block source, `code` as `ir-code` colors it, with the instruction's
# span lit up on `explore ir`'s bold reversed light blue, and the line the
# span starts on. A span outside the block shows the code alone.
def ir-source [row: record, code: string]: nothing -> record {
    let block = $row.block_span
    if $block == null { return {text: '(not available)', line: 1} }
    let span = $row.span
    if $span.start < $block.start or $span.end > $block.end or $span.start >= $span.end {
        return {text: $code, line: 1}
    }
    let from = $span.start - $block.start
    let to = $span.end - $block.start
    let lit = $"\e[1;7;94m(view span $span.start $span.end)\e[0m"
    {
        text: ([(ansi-slice $code 0 $from) $lit (ansi-slice $code $to ($block.end - $block.start))] | str join)
        line: (view span $block.start $span.start | split row "\n" | length)
    }
}

# Every field of an instruction at any depth, as `{field, value}` rows named
# by their path, such as `lit.String.start`.
def ir-fields [value: any, path: string = '']: nothing -> list<record> {
    match ($value | describe --detailed).type {
        record => {
            $value | transpose key item | each {|f|
                ir-fields $f.item (if $path == '' { $f.key } else { $"($path).($f.key)" })
            } | flatten
        }
        _ => [{field: $path, value: ($value | to nuon)}]
    }
}

# The inspector: the instruction, then every field and where it came from,
# as the `{title, markdown}` a panel shows.
def ir-inspect [row: record]: nothing -> record {
    let cell = {|text| $text | str replace --all '|' '\|' }
    let variant = if ($row.inst | describe) == string { $row.inst } else { $row.inst | columns | first }
    let fields = if ($row.inst | describe) == string { [] } else { ir-fields ($row.inst | get $variant) }
    let rows = $fields
    | append {field: span, value: $"($row.span.start)..($row.span.end)"}
    | append (if $row.comment != '' { [{field: comment, value: $row.comment}] } else { [] })
    | each {|f| $"| ($f.field) | `(do $cell $f.value)` |" }
    let markdown = [
        $"`($row.instruction) ($row.arguments)`"
        ''
        $"Variant **($variant)** in block ($row.block)"
        ''
        '| Field | Value |'
        '| --- | --- |'
        ...$rows
    ] | str join "\n"
    {title: $"Instruction ($row.'#')", markdown: $markdown}
}

# Step through a block's compiled code beside its source, as `explore ir`
# does: the source is colored as nu-highlight colors it, and the highlighted
# instruction's span lights up there, scrolled into view. ] or Enter follows the instruction into the
# command it calls, the closure it loads or the index it branches to, and
# [ comes back; g jumps to an index. The inspector docked on the right
# follows the highlighted instruction, and Space hides it or brings it back.
# Returns the instruction highlighted when the window closes.
#
#   demo ir { if ($env.HELLO? | is-not-empty) { $"Hello, ($env.HELLO)!" } else { 'Goodbye!' } }
#   use std/bench; demo ir bench
export def "demo ir" [
    target: any     # A closure, a block id, or the name of a custom command.
    --decl-id       # The target is a declaration id rather than a block id.
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let rows = ir-rows $target --decl-id=$decl_id
    let where = {|row, jumps: int|
        let back = match $jumps { 0 => '' 1 => '  ·  1 jump back' $n => $"  ·  ($n) jumps back" }
        $"Block ($row.block)  ·  instruction ($row.'#') of ($row.last + 1)($back)"
    }
    # The way back: where each jump left, newest last.
    let jumps = {|s| $s.vars.jumps? | default [] }
    let jumped = {|s| do $jumps $s | append {block: $s.values.insts.row.block, index: $s.values.insts.index} }
    let show = {|s|
        let row = $s.values.insts.row
        # Coloring a block's file is the slow part, so it happens once a block.
        let code = if $s.vars.code?.block? == $row.block { $s.vars.code.text } else { ir-code $row }
        let source = ir-source $row $code
        let update = {
            action: update
            values: {source: $source.text, where: (do $where $row (do $jumps $s | length))}
            scroll: {source: $source.line}
            vars: {code: {block: $row.block, text: $code}}
        }
        # The inspector follows the highlight while it's open.
        if $s.panel? == null { $update } else { $update | insert panel (ir-inspect $row) }
    }
    let forward = {|s|
        let to = ir-target $s.values.insts.row.inst
        if $to == null {
            return {action: notify, message: 'Nothing to jump to', level: warning}
        }
        if $to.kind == index {
            return {action: update, select: {insts: $to.id}, vars: {jumps: (do $jumped $s)}}
        }
        let loaded = try {
            {rows: (ir-rows $to.id --decl-id=($to.kind == decl))}
        } catch {|err|
            {error: $err.msg}
        }
        if 'error' in $loaded {
            return {action: notify, message: $loaded.error, level: warning}
        }
        {action: update, data: $loaded.rows, select: {insts: 0}, vars: {jumps: (do $jumped $s)}}
    }
    let back = {|s|
        let jumps = do $jumps $s
        if ($jumps | is-empty) {
            return {action: notify, message: "Can't go back any further", level: warning}
        }
        let to = $jumps | last
        let update = {action: update, select: {insts: $to.index}, vars: {jumps: ($jumps | drop)}}
        if $to.block == $s.values.insts.row.block { $update } else { $update | insert data (ir-rows $to.block) }
    }
    let goto = {|s|
        let index = try { $s.values.goto | into int } catch { -1 }
        if $index < 0 or $index > $s.values.insts.row.last {
            return {action: notify, message: $"No instruction ($s.values.goto)", level: warning}
        }
        {action: update, select: {insts: $index}, values: {goto: ''}, focus: insts, vars: {jumps: (do $jumped $s)}}
    }
    let step = {|s, by: int|
        let here = $s.values.insts
        {action: update, select: {insts: ([([($here.index + $by) 0] | math max) $here.row.last] | math min)}}
    }
    let first = ir-inspect $rows.0
    let done = $rows
    | gui row [
        (gui label (do $where $rows.0 0) --id where --bold --width '1fr')
        (gui textbox --id goto --placeholder 'Go to index (g)' --width 180 --on-submit $goto)
    ]
    | gui split --sizes ['62%' '1fr'] [
        (gui column [
            (gui label 'IR instructions' --bold)
            (gui table --id insts --columns ['#' instruction arguments comment] --focus --on-select $show --on-submit $forward)
        ])
        (gui column [
            (gui label 'Source code' --bold)
            # Wrapped, so a span far along a long line is still in view.
            (gui preview --id source --data (ir-source $rows.0 (ir-code $rows.0)).text)
        ])
    ]
    | gui bind ']' $forward
    | gui bind '[' $back
    | gui bind j {|s| do $step $s 1 }
    | gui bind k {|s| do $step $s (-1) }
    | gui bind g {|| {action: update, focus: goto} }
    | gui bind space {|s| {action: update, panel: (if $s.panel? == null { ir-inspect $s.values.insts.row })} }
    | gui bind q {|| {action: quit} }
    | gui bind escape {|| {action: update, values: {goto: ''}, focus: insts} }
    | gui panel $first.markdown --title $first.title
    | gui label '] or Enter follows  ·  [ goes back  ·  j k move  ·  g goes to  ·  Space shows or hides the inspector  ·  q quits' --status
    | show 'IR Explorer' $term $events --size [1440 760]
    let row = $done.values.insts.row
    {block: $row.block, index: $done.values.insts.index, instruction: ($"($row.instruction) ($row.arguments)" | str trim)}
}

# What's in a folder, biggest first. Folders are measured with `du`.
def disk-rows [dir: path] {
    ls -a $dir
    | par-each {|f|
        let size = if $f.type == dir {
            try { du $f.name | get 0.physical } catch { 0b }
        } else {
            $f.size
        }
        {name: ($f.name | path basename), type: $f.type, size: $size, path: ($f.name | path expand)}
    }
    | sort-by size --reverse
}

# See what takes up a folder: a chart and a table, biggest first.
# Double-click a folder to go into it; Up goes back. Returns the last folder.
export def "demo disk" [
    dir: path = .
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let open_row = {|s|
        let row = $s.values.items.row
        if $row.type != dir {
            return {action: notify, message: $"($row.name) is a file of ($row.size)", level: info}
        }
        {action: update, data: (disk-rows $row.path), values: {here: (tilde $row.path)}}
    }
    # The label holds the folder shown, with the home directory as `~`.
    let go_up = {|s|
        let parent = $s.values.here | path expand | path dirname
        {action: update, data: (disk-rows $parent), values: {here: (tilde $parent)}}
    }
    let dir = $dir | path expand
    let done = disk-rows $dir
    | gui row [
        (gui button Up --id up $go_up)
        (gui label (tilde $dir) --id here --bold)
    ]
    | gui split --vertical --sizes ['40%' '1fr'] [
        (gui chart --kind bar --x name --y size --title 'Largest items' {|rows| $rows | first 12 })
        (gui table --id items --columns [name type size] --on-submit $open_row)
    ]
    | gui label 'Double-click a folder to open it' --status
    | show 'Disk usage' $term $events --size [900 640]
    $done.values.here | path expand
}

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

# `git status` as rows: the two status letters and the path.
def git-rows [repo: path] {
    ^git -C $repo status --porcelain=v1 --untracked-files=all
    | lines
    | each {|l| {status: ($l | str substring 0..1), file: ($l | str substring 3..)} }
}

# What `git diff` says about one file, staged and unstaged, or the whole
# file when git doesn't track it yet.
def git-diff [repo: path, row: record] {
    if $row.status == '??' {
        return (open --raw ($repo | path join $row.file) | decode utf-8)
    }
    let staged = ^git -C $repo diff --color=always --cached -- $row.file
    let unstaged = ^git -C $repo diff --color=always -- $row.file
    [$staged $unstaged] | where $it != '' | str join (char nl)
}

# Stage and unstage files with their diffs beside them. Returns the ticked
# rows when you press Done.
export def "demo git" [
    repo: path = .
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let repo = $repo | path expand
    if (^git -C $repo rev-parse --is-inside-work-tree | complete | get exit_code) != 0 {
        error make {msg: $"($repo) isn't in a git repository"}
    }
    let run_on_ticked = {|s, verb: string, args: list|
        let files = $s.values.files.checked | get file
        if ($files | is-empty) {
            return {action: notify, message: $"Tick the files to ($verb)", level: warning}
        }
        ^git -C $repo ...$args -- ...$files
        {action: notify, message: $"($verb): ($files | length) files", level: success, values: {files: (git-rows $repo)}}
    }
    let done = git-rows $repo
    | gui split --sizes ['40%' '1fr'] [
        (gui table --id files --multi --columns [status file])
        (gui preview --from files {|row| git-diff $repo $row })
    ]
    | gui row [
        (gui button Stage --id stage --variant primary {|s| do $run_on_ticked $s stage [add] })
        (gui button Unstage --id unstage {|s| do $run_on_ticked $s unstage [restore --staged] })
        (gui button Refresh --id refresh {|| {action: update, values: {files: (git-rows $repo)}} })
        (gui button Done --id done {|| {action: submit} })
    ]
    | gui label (tilde $repo) --status
    | show 'Git status' $term $events --size [1000 620]
    if $done.action == submit { $done.selected }
}

def todo-load [file: path] {
    if ($file | path exists) { open $file } else { [] }
}

def todo-save [file: path, items: list] {
    $items | to nuon | save -f $file
    $items
}

# A to-do list kept in a nuon file. Enter adds a task, double-click ticks
# one off, Clear done drops the finished ones. Returns the list.
export def "demo todo" [
    file: path = '~/.todo.nuon'
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let file = $file | path expand
    let add = {|s|
        let task = $s.values.task | str trim
        if ($task | is-empty) { return null }
        let items = todo-load $file | append {done: false, task: $task, added: (date now | format date '%Y-%m-%d %H:%M')}
        {action: update, values: {tasks: (todo-save $file $items), task: ''}}
    }
    let toggle = {|s|
        let index = $s.values.tasks.index
        let items = todo-load $file
        if $index == null or $index >= ($items | length) { return null }
        let items = $items | update $index {|t| $t | update done (not $t.done) }
        {action: update, values: {tasks: (todo-save $file $items)}}
    }
    let clear = {|s| {action: update, values: {tasks: (todo-save $file (todo-load $file | where not done))}} }
    gui row [
        (gui textbox --id task --placeholder 'New task' --width '1fr' --focus --on-submit $add)
        (gui button Add --id add --variant primary $add)
    ]
    | gui table --id tasks --data (todo-load $file) --columns [done task added] --on-submit $toggle
    | gui row [
        (gui button 'Tick off' --id toggle $toggle)
        (gui button 'Clear done' --id clear --variant danger $clear)
    ]
    | gui label (tilde $file) --status
    | show 'To do' $term $events --size [640 480]
    todo-load $file
}

# The renames a find and replace would make in a folder. `change` says
# what happens: rename, nothing, or why not (the name is taken, or two
# files would get the same one).
def rename-plan [dir: path, find: string, replace: string, regex: bool] {
    let plan = ls $dir | where type == file | each {|f|
        let old = $f.name | path basename
        let new = if ($find | is-empty) {
            $old
        } else if $regex {
            try { $old | str replace --all --regex $find $replace } catch { $old }
        } else {
            $old | str replace --all $find $replace
        }
        {old: $old, new: $new}
    }
    let taken = $plan | get old
    let clashes = $plan | where old != new | get new | uniq --repeated
    $plan | each {|p|
        let change = if $p.new == $p.old {
            ''
        } else if ($p.new in $clashes) {
            'clash'
        } else if ($p.new in $taken) {
            'name taken'
        } else {
            'rename'
        }
        $p | insert change $change
    }
}

# Rename many files at once with find and replace, plain or regex, and see
# every new name before anything changes. Returns the folder's file names.
export def "demo rename" [
    dir: path = .
    --find: string = ''     # Text to start the Find box with.
    --replace: string = ''  # Text to start the Replace box with.
    --term                  # Draw in the terminal.
    --events: list          # Replay these gui debug events instead of showing it.
] {
    let dir = $dir | path expand
    let plan_of = {|s| rename-plan $dir $s.values.find $s.values.replace $s.values.regex }
    let preview = {|s| {action: update, values: {plan: (do $plan_of $s)}} }
    let apply = {|s|
        let todo = do $plan_of $s | where change == rename
        for r in $todo {
            mv --no-clobber ($dir | path join $r.old) ($dir | path join $r.new)
        }
        {action: notify, message: $"Renamed ($todo | length) files", level: success, values: {plan: (do $plan_of $s)}}
    }
    gui form [
        (gui textbox --id find --label Find --value $find --focus --on-change $preview)
        (gui textbox --id replace --label 'Replace with' --value $replace --on-change $preview)
        (gui switch 'Regular expression' --id regex --label Mode --on-change $preview)
    ]
    | gui table --id plan --data (rename-plan $dir $find $replace false) --columns [old new change]
    | gui row [
        (gui button Rename --id rename --variant primary $apply)
        (gui button Close --id close {|| {action: quit} })
    ]
    | gui label (tilde $dir) --status
    | show 'Rename files' $term $events --size [820 560]
    ls $dir | where type == file | get name | path basename
}

# Every kind of control, to see the light and dark themes. The Dark mode
# switch flips between them; the settings button or Cmd-, (Ctrl-, on Linux
# and Windows) also picks one, or follows the system. Returns the values.
export def "demo theme" [
    --dark          # Start in the dark theme.
    --term          # Draw in the terminal.
    --events: list  # Replay these gui debug events instead of showing it.
] {
    let flip = {|s| {action: update, theme: (if $s.values.dark { 'dark' } else { 'light' })} }
    let files = [
        [name type size modified];
        [README.md file 14.8kB 2026-11-28]
        [src dir 288B 2026-11-29]
        [Cargo.toml file 4.0kB 2026-11-29]
        [notes.txt file 1.2kB 2026-11-20]
    ]
    let done = gui row [
        (gui label 'Controls' --size h2)
        (gui switch 'Dark mode' --id dark --checked=$dark --on-change $flip)
    ]
    | gui row [
        (gui button Primary --id primary --variant primary {|| {action: notify, message: 'Primary pressed', level: success} })
        (gui button Default --id default {|| {action: notify, message: 'Default pressed', level: info} })
        (gui button Outline --id outline --variant outline {|| null })
        (gui button Ghost --id ghost --variant ghost {|| null })
        (gui button Danger --id danger --variant danger {|| {action: notify, message: 'Danger pressed', level: error} })
    ]
    | gui split --sizes ['50%' '1fr'] [
        (gui form [
            (gui textbox --id name --label Name --placeholder 'Ada Lovelace')
            (gui select [Small Medium Large] --id size --label Size --selected 1)
            (gui slider --id volume --label Volume --min 0 --max 100 --value 60)
            (gui radio [One Two Three] --id pick --label Pick --horizontal --selected 0)
        ])
        (gui column [
            (gui checkbox 'A checkbox' --id check --checked)
            (gui switch 'A switch' --id toggle)
            (gui progress --id bar --value 0.6 --label Progress)
            (gui label 'Muted text' --muted)
            (gui table --id files --data $files)
        ])
    ]
    | gui label 'A status line' --status
    | show Theme $term $events --size [900 600] --theme (if $dark { 'dark' } else { 'light' })
    if $events != null { $done } else { $done.values }
}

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

# A system dashboard that refreshes itself: memory and CPU per core,
# processes you can filter, disks and network. Ctrl-R refreshes now,
# Ctrl-Q quits. Double-click a process to return it, as in
#   demo dashboard | get selected.pid | kill $in
export def "demo dashboard" [
    --every: duration = 2sec  # How often to refresh.
    --term                    # Draw in the terminal.
    --events: list            # Replay these gui debug events instead of showing it.
] {
    let refresh = {||
        let s = dash-state
        {
            action: update
            values: {
                mem: $s.mem, memtext: $s.mem_text, swap: $s.swap, load: $s.load
                cores: $s.cores, procs: $s.procs, disks: $s.disks, net: $s.net, uptime: $s.uptime
            }
        }
    }
    let s = dash-state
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
        (gui chart --id cores --kind bar --x name --y cpu_usage --title 'CPU use per core, %' --data $s.cores)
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
