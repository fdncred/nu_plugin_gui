# `demo git`. Load it with `use examples/git.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show tilde]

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
