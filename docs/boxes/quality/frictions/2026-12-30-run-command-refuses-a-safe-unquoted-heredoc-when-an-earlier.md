---
kind: entry
status: fixing
title: run_command refuses a safe unquoted heredoc when an earlier, unrelated command of the call holds JSON in single quotes, and blames the heredoc
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:d5d5915f-3f1d-4a0f-83bd-8e0c09d09d76'
- '2026-12-30 inbox -> fixing codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: d5d5915f-3f1d-4a0f-83bd-8e0c09d09d76
severity: low
status_since: 2026-12-30
tool: run_command
---

**Seen:** a call with a `codescout box` command, a `printf` that writes a small stub with JSON in it, a later `$PATH`, and an unquoted heredoc whose body holds only a name set on the first line. It was refused. The body was safe.

**Smallest case that is refused:**

    E=x
    printf '#!/bin/sh\necho "{\\"a\\": null}"\n' >/dev/null; PATH=/usr/bin:$PATH true | tail -1
    codescout box scratch list >/dev/null
    cat <<EOF
    Entry: $E
    EOF

The error says that the heredoc is unquoted and expands `$` in its body. The `Found:` part names `$PATH true | tail -1`, which is outside the body.

**The same call without the `printf` line passes**, with the same `$PATH` and the same heredoc. So the JSON-like text in the `printf` seems to start the checked region, though it is no argument of `codescout`. The guard's code was not read.

**Cost:** one turn. **Would help:** start the region only at JSON that is an argument of the codescout command, and let the message name what it found.
