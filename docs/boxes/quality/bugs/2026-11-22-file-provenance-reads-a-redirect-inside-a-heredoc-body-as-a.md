---
kind: entry
status: fixed
title: file-provenance reads a redirect inside a heredoc body as a write, so a document body that shows echo x > src/main.rs names src/main.rs as a target
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-22 open -> fixed codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
severity: medium
status_since: 2026-11-22
unverified: 'Not established: how often a real body holds such text (one of 4 short-form creates read shows junk targets); whether a Rust file was ever formatted on this evidence.'
---

**Summary:** `static_targets` (bundled/write_targets.py) runs `BASH_WRITE_PATTERNS` over the whole command text, heredoc bodies included. A document body passed with `codescout doc create|update --body - <<EOF`, or with `codescout call doc ... --text body -`, that holds `echo x > src/main.rs` makes the scan credit the session with a write to `src/main.rs`. `bundled/fmt-mine.sh` formats the paths that the scan calls MINE, so a false author could let it format a Rust file that a peer owns. That last step is not shown.

**Symptom:** this call

```python
static_targets("Bash", {"command": "codescout doc create --kind plan --title t --rel-path docs/p.md --body - <<'EOF'\nrun: echo x > src/main.rs\nand cp a.txt b.txt\nEOF"})
```

returns `['src/main.rs', 'docs/p.md']`. In the real corpus, the create of `docs/research/2026-11-22-artifact-identity-e5-e8-rescout.md` (session 71d13fb6, 2026-11-22T10:37Z) returns the right path and two junk ones: a backtick with a comma, and `src/cli/boxes/` with a backtick and a comma.

**Reproduction:** run the call above with `python3 -I -c` after `sys.path.insert(0, 'scripts')` and `import write_targets as wt`, then `list(wt.static_targets(...))`. HEAD `ae9daafb77ac662ffb349b2e1bbc95a3eb5b9978`.

**Root cause:** `bundled/write_targets.py:490` loops `BASH_WRITE_PATTERNS` (defined at `:129`; the first pattern is a redirect, `>>?\s*([^\s;&|<>]+)`) over `cmd`, with no exclusion of heredoc bodies or quoted text. `_in_shell_syntax` (`:359`) tells shell syntax from text, and the door matches use it. The write patterns do not. Measured by the call in Symptom.

**Evidence:** the Symptom output, from this checkout on 2026-11-22. The archived bug of 2026-09-15 on a relocating verb that is not a command fixed the same class for `mv`; no test or bug found names the redirect pattern in a heredoc body.

**Fix:** `bundled/write_targets.py`: `_is_command_text` guards the write patterns in `static_targets` and the relocators in `relocation_targets`. A match counts only where `_in_shell_syntax` says it is shell syntax. A write inside a quoted `bash -c` string now reads as UNKNOWN, on purpose.

**Tests added:** `tests/test_write_targets_command_text.py` (35 cases, each for `Bash` and `run_command`). Mutation: turning off the guard of `relocation_targets` reddens 2 cases, turning off the guard of the write patterns reddens 19.

**Resume:** none; fixed.

## Fix provenance

- **SHA:** 7098a55ef (experiments)
- **patch-id:** 0afde3fce608

## Closed

Fixed in `7098a55ef`. The Python lane of `gate.sh` passed (2455 passed). The full gate was red on a peer's test, `cli::boxes::check::tests::tags_that_differ_only_in_spelling_are_a_finding` (commit `54e979c32`), and `fmt-mine` refused for ownership; neither touches this change. Known loss, by design: a write inside a quoted `bash -c` string reads as UNKNOWN, and one test holds that.
