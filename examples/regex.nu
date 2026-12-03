# `demo regex`. Load it with `use examples/regex.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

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
