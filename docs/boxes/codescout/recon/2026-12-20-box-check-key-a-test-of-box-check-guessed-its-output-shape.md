---
kind: entry
status: open
title: 'box-check-key: a test of box check guessed its output shape twice; check prints its text to the terminal, not into the Outcome'
created: 2026-12-20
entry_kind: friction
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
status_since: 2026-12-20
---

**What happened:** the red test for `box check <collection>` failed twice on its setup line, not on the behaviour. First, `drive(.., "check", ..)` returned an empty `stdout`: `check::check_box` and `root::check_root` write the text to `std::io::stdout()` while they run (so a `check.py` can follow), and the `Outcome` carries only the exit code. Second, I expected the scope to start `check: harness/evals/recon`; it is `check: recon (docs/boxes/harness/evals/recon)`, the key as typed. Each wrong red cost one slot run (9 to 24 minutes on a shared pool).

**What I did:** read the `--json` object (`scope`, `notes`) and match the folder in the scope.

**Worth keeping:** before a test asserts on a box verb's output, run the verb once on a real box and read the shape; for `check`, test through `--json`.
