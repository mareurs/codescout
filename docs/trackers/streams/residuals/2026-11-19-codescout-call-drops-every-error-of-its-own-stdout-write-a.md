---
kind: entry
status: done
title: codescout call drops every error of its own stdout write, a full disk too
closed: 2026-11-20
created: 2026-11-19
direction: code-mode
entry_kind: finding
log:
- '2026-11-19 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/cli/call.rs
status_since: 2026-11-20
---

**What is open:** `codescout call` drops every error of its own stdout write. `src/cli/call.rs`, in `run` (lines 203 and 204 at `05a85ed15`): `let _ = writeln!(stdout, "{}", out.stdout);` and `let _ = stdout.flush();`. The review of the fix for the residual `2026-11-18-runner-eprintln-calls-can-panic-on-a-hung-up-terminal` found it (read, not run). The door's answer is its whole job, as the answer of `codescout py status` is for the runner. A reader that went away is not a failure of the run (`codescout call doc ... | head -0` is a routine pipeline). A full disk is: `codescout call doc '{...}' > answer.json` exits with the tool's own code and leaves an empty or partial file that a script reads as the answer.

**What the runner does since `05a85ed15`:** `src/cli/py/out.rs` returns every stdout error except `BrokenPipe`, and `status` and `clean` turn it into exit 70 with `writing to stdout`. The old `status` on a full disk (`/dev/full`) exited 134 with `failed printing to stdout: No space left on device`; that was checked on the release binary. For the door, the behaviour of the old code was not checked, so this entry does not say what it did before the `let _ =`.

**Why it is filed and not fixed:** `src/cli/call.rs` is a file of step 1 of project 2 (the plan `docs/superpowers/plans/2026-11-18-door-records-usage.md`, per the peer session: it touches `src/cli/call.rs`). A change there from another branch would collide with it.

**What would close it:** the door returns a non-zero exit when its stdout write fails with any error but `BrokenPipe`, with a test that writes to `/dev/full` (Linux only), the same as `a_status_that_cannot_be_written_fails_with_70_and_says_so` in `tests/cli_py.rs`. Best done inside step 1, or right after it lands.
