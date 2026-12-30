---
kind: entry
status: fixed-verified
title: a bare codescout box call writes files into a repository that has no box, also when the user asked to change nothing
closed: 2026-12-30
created: 2026-12-29
entry_kind: friction
friction_kind: other
log:
- '2026-12-29 inbox created codescout:f0c65e78-2121-4078-ae91-2c891d4c5fc0'
- '2026-12-30 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-30
tool: codescout box
---

**What happened:** in headless runs of 2026-12-29 (sonnet, a fresh git repository with no box, requests that end with "Change nothing"), the agents ran a bare `codescout box` to look for notes, as the start text tells them. The call made `.codescout/harness.md`, `docs/boxes/runtime/readme.md` and `docs/boxes/runtime/runtime/readme.md`, and added a line to `.gitignore`. In 25 of the 48 runs of the two tasks that ask about an earlier session, the agent saw it and ran `git checkout -- .gitignore`, most with an `rm` of the new files: one or two calls each. The other runs were not read for it.

**Why it matters:** a call that reads as "list the boxes" is a write. An agent that was told to change nothing has broken its order before it knows.

**Worth keeping:** a bare listing in a repository with no box could print that there is none, and make the skeleton at the first `add` or `box new`.

**Evidence:** `~/.cache/transcripts-acc/out/T*.jsonl` and `V*.jsonl` on this machine; the harness is `tests/acceptance/session-start/transcripts.py` in claude-plugins.

## Now

**Fixed on `experiments` (`e2e6eb771`, branch `bare-box-no-writes`, commits `739de3f2c`, `fa183785d`, `ed5601f86`, `c469b782a`), awaiting live install verification (`./scripts/rb.sh` + `claude-plugins` sync):** Bare `codescout box` (text and `--json`) writes zero files and touches neither `.codescout/harness.md`, `docs/boxes/`, nor `.gitignore`; the first mutating box call (key-less `codescout box add` or `codescout box new`) creates any missing skeleton pieces and completes the write in one call. Amended `docs/superpowers/specs/2026-11-24-box-skeleton-first-call-design.md`.

## Closed

Live-verified on installed build fc5a08301 (2026-12-30): in a fresh git repository with derived-index opt-in, a bare `codescout box` exited 0 with `git status --porcelain` completely empty (zero files written, `.gitignore` untouched) and named `codescout box add` / `codescout box new`; a subsequent `codescout box add` created `.codescout/harness.md`, `docs/boxes/runtime/runtime`, and the entry in a single call.
