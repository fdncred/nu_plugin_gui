# `demo files`. Load it with `use examples/files.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show tilde]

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
