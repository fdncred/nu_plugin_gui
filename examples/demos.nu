# Demos for nu_plugin_gui, one file each. Load every one with
# `use examples/demos.nu *`, or one with `use examples/counter.nu *`, then run
# `demo files`, `demo form` and so on. Each returns what `gui run` returns.
#
# The first seven show one feature each. The rest are utilities, from a
# one-line question to a system dashboard. Each utility takes --term to draw
# in the terminal, and --events to replay `gui debug` events with no window
# at all, which is how test-demos.nu checks them. common.nu holds what the
# demos share.

export use files.nu *
export use form.nu *
export use counter.nu *
export use clock.nu *
export use procs.nu *
export use config.nu *
export use tour.nu *
export use confirm.nu *
export use pick.nu *
export use convert.nu *
export use env.nu *
export use regex.nu *
export use ir.nu *
export use disk.nu *
export use timer.nu *
export use git.nu *
export use todo.nu *
export use rename.nu *
export use theme.nu *
export use dashboard.nu *
