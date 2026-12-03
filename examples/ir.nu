# `demo ir`. Load it with `use examples/ir.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

# A block's compiled code as rows for `demo ir`'s table, from `view ir`.
# The arguments are colored as nu_plugin_explore_ir colors them: a call's
# and a loaded block's light cyan, a branch's light green. Comments are
# dimmed. Each row also carries what hooks need: the plain text, the
# instruction itself, its span, and its block's id, span and last index.
def ir-rows [target: any, --decl-id]: nothing -> list<record> {
    let ir = view ir --json --decl-id=$decl_id $target | from json
    let last = ($ir.formatted_instructions | length) - 1
    $ir.formatted_instructions | enumerate | each {|f|
        # `view ir` pads the name into a column; the table lines it up.
        let text = $f.item | parse --regex '^(?<op>\S+)\s*(?<args>.*)$' | first
        let inst = $ir.ir_block.instructions | get $f.index
        let comment = $ir.ir_block.comments | get $f.index
        # A branch of `ir-target` that leads nowhere returns no value, which
        # a variable holds as null.
        let to = ir-target $inst
        let color = match $to.kind? {
            decl | block => (ansi light_cyan)
            index => (ansi light_green)
            _ => ''
        }
        {
            '#': $f.index
            instruction: $text.op
            arguments: (if $color == '' { $text.args } else { $"($color)($text.args)(ansi reset)" })
            comment: (if $comment == '' { '' } else { $"(ansi attr_dimmed)(ansi attr_italic)($comment)(ansi reset)" })
            plain: {arguments: $text.args, comment: $comment}
            inst: $inst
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
    | append (if $row.plain.comment != '' { [{field: comment, value: $row.plain.comment}] } else { [] })
    | each {|f| $"| ($f.field) | `(do $cell $f.value)` |" }
    let markdown = [
        $"`($row.instruction) ($row.plain.arguments)`"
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
    # By place on screen, so a sorted table steps in the order it shows.
    let step = {|s, by: int|
        let here = $s.values.insts
        {action: update, select: {insts: {position: ([($here.position + $by) 0] | math max)}}}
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
    {block: $row.block, index: $done.values.insts.index, instruction: ($"($row.instruction) ($row.plain.arguments)" | str trim)}
}
