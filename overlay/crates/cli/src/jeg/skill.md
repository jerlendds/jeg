# Jeg editor automation

Run these offline, even when the editor is closed.

    jeg commands
    jeg commands host.snapshot
    jeg mod check ./my-mod

Use the returned schemas for command IDs and JSON arguments. Check evaluates
the initial mod render with fixture data. Inspect the deferred checks in the result.

    jeg app list
    jeg app status --window 1
    jeg app do host.snapshot '{"topic":"focus"}' --window 1
    jeg screenshot ./panel.png --window 1

Replace 1 with a listed window ID. Omit --window for a single workspace.
Pass --profile DATA_DIR to list or target another running profile. Use a new
PNG path. Check the exit code and the JSON ok field before using value.

On Linux, ja commands, ja check, ja status, ja do and ja shot forward to
the corresponding commands above. ja --skill covers terminals and machines.
