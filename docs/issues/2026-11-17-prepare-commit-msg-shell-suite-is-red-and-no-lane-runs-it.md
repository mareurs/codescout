---
id: '359d2d88a82ba5c8'
kind: bug
status: open
title: prepare-commit-msg shell suite is red since 41bfc5311 and no lane I found runs it
tags:
- cluster/declared-not-wired
opened: 2026-11-17
owner: marius
severity: low
---

## Summary

`tests/prepare-commit-msg-session-id.sh` fails one assertion on `experiments` (20 passed, 1 failed): "and so is an --amend of it". The suite expects an amend of an acked commit to be silent. Since `41bfc5311` (2026-11-08) the hook warns about a `Co-Authored-Session-Id` token that has no harness prefix, and an amend of an acked commit carries such a token, so it warns. The suite was not updated, and no lane that I found runs it, so nobody saw the red for nine days. Found 2026-11-17 while taking the suite as a regression oracle for a change to the hook.

## Class fit

A test is declared and exists, but no lane executes it, so its result informs nobody. That is the trait of the class `declared-not-wired`. The case differs from the class's other members in one way: the commit that changed the behaviour did update a test, a Python one in a wired lane, and left the older shell suite for the same hook behind.

## Symptom (Effect)

`bash tests/prepare-commit-msg-session-id.sh` prints `passed=20 failed=1`. The failing line is the assertion at `tests/prepare-commit-msg-session-id.sh:212` (`eq "and so is an --amend of it"`). The hook's stderr was `prepare-commit-msg-session-id: Co-Authored-Session-Id has a token with no harness prefix (bbbbbbbb-...). The publish guard reads it as a Claude Code session. ... A bare Claude Code id is correct as it is.`

## Reproduction

1. `bash tests/prepare-commit-msg-session-id.sh` on `experiments` at `ed25461dd`.
2. Read the last lines: one FAIL, the --amend case. It reproduces in the shared checkout and in a clean worktree of that commit.

## Environment

`experiments` at `ed25461dd`. The suite builds throwaway repositories, so the result does not depend on this checkout's state.

## Root cause

Two facts, both read:

- `41bfc5311` added a check to `scripts/prepare-commit-msg-session-id.sh` that names any `Co-Authored-Session-Id` token without a `codex:` or `claude-code:` prefix. Its own text says "A bare Claude Code id is correct as it is", so it also fires on legitimate Claude ids. The commit added a test to `tests/test_codex_publish_hold.py` and did not touch `tests/prepare-commit-msg-session-id.sh`.
- On a first acked commit the hook writes the co-author trailer after its check, so that commit is silent (the earlier assertion at line 210 passes). On an amend the token is already in the message, so the check fires. The shell suite asserts silence for both.

Which side is wrong is a decision: either the warning should not fire for a token that the hook wrote itself (the hook is noisy on every amend of an acked commit), or the suite is stale and the warning on amend is intended.

Why nothing caught it: I found no runner for this suite in `scripts/gate.sh`, `.github/`, `tests/*.rs` or `scripts/*.py` (a grep, not a proof that no lane exists). Other shell suites do have a Rust wrapper, for example `tests/worktree_remove_script.rs`.

## Evidence

Run on 2026-11-17 in the shared checkout and in a clean worktree of `ed25461dd`: both print `passed=20 failed=1` with the same line failing. `git log` of the two files: the script changed on 2026-11-08 (`41bfc5311`), the suite last on an earlier date.

## Hypotheses tried

That the failure comes from the worktree: refuted, the shared checkout gives the same result.

## Fix

Not started. Two decisions, then a wiring step:

1. Decide the intended behaviour for an amend of an acked commit (silent, or warn).
2. Make the hook and the suite agree.
3. Wire the suite into a lane, or fold its cases into the Python lane, so the next change to the hook cannot leave it behind. Check `tests/pre-push-foreign-session-guard.sh` and `tests/hooks-discrimination.sh` for the same gap before choosing.

## Tests added

N/A. The existing suite is the test. It fails today.

## Workarounds

Read this failure as the known one when you run the suite as an oracle: 20 passed, 1 failed, the --amend case. Any other failure is new.

## Resume

Open, 2026-11-17. Not started. The session-bridge generalization work uses the suite as an oracle with this one known failure (memory `research/session-bridge-git-hooks-generalization-20261117`).

## References

- Commit `41bfc5311` (`fix(hooks): prepare-commit-msg names a bare Co-Authored-Session-Id token ...`).
- `tests/test_codex_publish_hold.py` (the test that commit added).
- `docs/issues/2026-11-06-codex-coauthor-trailer-missing-namespace.md` (the issue behind that commit).
