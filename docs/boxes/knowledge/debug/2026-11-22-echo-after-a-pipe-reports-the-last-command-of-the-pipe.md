---
kind: entry
status: current
title: echo $? after a pipe reports the last command of the pipe
blind_spot: The file form loses the live view of the output; read the file after.
created: 2026-11-22
entry_kind: pitfall
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
question: How do I read the real exit status of a command whose output I trim with tail?
run: cmd > out.txt 2>&1; echo "REAL exit=$?"  then read out.txt
source: docs/trackers/reconnaissance-patterns.md:8056
status_since: 2026-11-22
verified_at: source text read 2026-11-23; behaviour not re-run (it is POSIX shell semantics)
---

Copied from `docs/trackers/reconnaissance-patterns.md`, lines 8056 to 8076 (observed 2026-09-02 by two sessions in the same hour).

**Wrong:**

```
python3 scripts/pre-commit-ledger-counts.py 2>&1 | tail -15; echo "exit=$?"
```

It printed `exit=0`. The hook exited 1 the whole time: `$?` is the exit status of the last command of the pipeline, here `tail`. A peer's correct report was nearly dismissed on the strength of that number.

**Right:**

```
python3 scripts/pre-commit-ledger-counts.py > /tmp/hook-out.txt 2>&1
echo "REAL exit=$?"
```

Read the output file afterwards. `set -o pipefail` or `${PIPESTATUS[0]}` also work in bash; the source gives the file form.

Not re-run on 2026-11-23: the text was read at its source, the behaviour was not tested.
