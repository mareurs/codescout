---
kind: entry
status: open
title: file-provenance reads a redirect inside a heredoc body as a write, so a document body that shows echo x > src/main.rs names src/main.rs as a target
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
severity: medium
status_since: 2026-11-22
unverified: 'Not established: how often a real body holds such text (one of 4 short-form creates read shows junk targets); whether a Rust file was ever formatted on this evidence.'
---

**Summary:** `static_targets` (scripts/write_targets.py) runs `BASH_WRITE_PATTERNS` over the whole command text, heredoc bodies included. A document body passed with `codescout doc create|update --body - <<EOF`, or with `codescout call doc ... --text body -`, that holds `echo x > src/main.rs` makes the scan credit the session with a write to `src/main.rs`. `scripts/fmt-mine.sh` formats the paths that the scan calls MINE, so a false author could let it format a Rust file that a peer owns. That last step is not shown.

**Symptom:** this call

```python
static_targets("Bash", {"command": "codescout doc create --kind plan --title t --rel-path docs/p.md --body - <<'EOF'\nrun: echo x > src/main.rs\nand cp a.txt b.txt\nEOF"})
```

returns `['src/main.rs', 'docs/p.md']`. In the real corpus, the create of `docs/research/2026-11-22-artifact-identity-e5-e8-rescout.md` (session 71d13fb6, 2026-11-22T10:37Z) returns the right path and two junk ones: a backtick with a comma, and `src/cli/boxes/` with a backtick and a comma.

**Reproduction:** run the call above with `python3 -I -c` after `sys.path.insert(0, 'scripts')` and `import write_targets as wt`, then `list(wt.static_targets(...))`. HEAD `ae9daafb77ac662ffb349b2e1bbc95a3eb5b9978`.

**Root cause:** `scripts/write_targets.py:490` loops `BASH_WRITE_PATTERNS` (defined at `:129`; the first pattern is a redirect, `>>?\s*([^\s;&|<>]+)`) over `cmd`, with no exclusion of heredoc bodies or quoted text. `_in_shell_syntax` (`:359`) tells shell syntax from text, and the door matches use it. The write patterns do not. Measured by the call in Symptom.

**Evidence:** the Symptom output, from this checkout on 2026-11-22. The archived bug of 2026-09-15 on a relocating verb that is not a command fixed the same class for `mv`; no test or bug found names the redirect pattern in a heredoc body.

**Fix:** not made. Keep a write-pattern match only where `_in_shell_syntax(cmd, match.start())` is true.

**Tests added:** none.

**Resume:** write the failing test with the Symptom command, apply `_in_shell_syntax` to each pattern match, then run the gate.
