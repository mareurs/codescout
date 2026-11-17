---
id: 3c4d5f5350dd950c
kind: bug
status: fixed
title: prepare-commit-msg shell suite is red since 41bfc5311 and no lane I found runs it
tags:
- cluster/declared-not-wired
closed: 2026-11-17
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

Done on `experiments` in `a124f888a`:

1. Decision: an amend of an acked commit is silent. The hook wrote that co-author token itself, and the suite's own comment already stated the intent. `scripts/prepare-commit-msg-session-id.sh` now skips a bare token that this run's `CODESCOUT_INDEX_ACK` names. A bare token the ack does not name is still reported, so the nudge for a mistaken Codex id stays (`tests/test_codex_publish_hold.py` still passes, 41 tests).
2. `tests/prepare-commit-msg-session-id.sh` is 22 of 22. The new case "a bare token the run's ack does not name is still reported" is the control.
3. `tests/prepare_commit_msg_session_id_script.rs` runs the suite under `cargo test`, so the gate covers it (pattern of `tests/worktree_remove_script.rs`).
4. The gap check: `tests/hooks-discrimination.sh` and `tests/pre-push-foreign-session-guard.sh` are NOT unwired. `.github/workflows/ci.yml` runs them (job `shell-tests` and job `push-guard-tests`). The root-cause text above says no runner exists for "this suite", which was true only for the prepare-commit-msg suite. `./scripts/gate.sh` does not run those two; only CI does.

## Tests added

- `tests/prepare-commit-msg-session-id.sh`: one new case, the control above.
- `tests/prepare_commit_msg_session_id_script.rs`: the wrapper.

Mutations run on a scratch copy of the tree (the live hook was not touched):

- Filter disabled (the `case` never matches): exactly one failure, `and so is an --amend of it`. That is the original red.
- Filter skips every token: exactly one failure, `a bare token the run's ack does not name is still reported`.

Not verified: that the wrapper itself goes red when the suite goes red. It copies the failure-path code of `tests/worktree_remove_script.rs` and was run only green.

## Workarounds

None needed. The suite is 22 of 22 and runs in the gate. Before the fix, the known failure was the --amend case (20 passed, 1 failed).

## Resume

Fixed 2026-11-17 in `a124f888a` on `experiments` (not pushed). `./scripts/gate.sh` exited 0 (FMT, CLIPPY, LEAN, DEFAULT all 0; 1842 Python tests passed). The wrapper test ran green in the gate's slot.

## Fix provenance

- **SHA:** `a124f888a` (`experiments`)
- **patch-id:** `1fad73341371`

## References

- Commit `41bfc5311` (`fix(hooks): prepare-commit-msg names a bare Co-Authored-Session-Id token ...`).
- `tests/test_codex_publish_hold.py` (the test that commit added).
- `docs/issues/2026-11-06-codex-coauthor-trailer-missing-namespace.md` (the issue behind that commit).
