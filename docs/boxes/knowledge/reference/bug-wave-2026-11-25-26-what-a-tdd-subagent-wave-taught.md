---
kind: entry
status: in-force
title: 'Bug wave 2026-11-25/26: what a TDD subagent wave taught'
anchors:
- docs/conventions/parsers-over-a-namespace.md sha256:5b8b26b5f540cb2c4a841ba570926310e4f57820a04521c18697389d21963d00
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `bug-wave-lessons-20261126` on 2026-12-14.**

Provenance: "verified" = I ran or read it this session; "report" = a subagent said so, not re-run by me.

## Picking bugs (verified)
- Of 7 bugs dispatched by title and severity alone, 4 came back with no fix: two `zombie` entries
  (never reproduced), one whose remedy text lives in `claude-plugins`, one needing an operator decision.
- Filter before dispatch: `status: open|investigating` only, then grep each entry for
  "not reproduced", "never reproduced", "operator decision", and check where the cited file lives.
- A subagent that stops with "no repro, no mechanism" is a valid result. Do not re-dispatch it.

## The gate on the shared checkout (verified)
- `./scripts/gate.sh` compiles the working tree, so it fails on a peer's uncommitted red test or
  half-written fix. Three of four gate reds this session were a peer's in-flight work. Check
  `git log` for new peer commits touching the failing test names before blaming your change.
- To tell, run the failing tests in a clean `git worktree add --detach` of HEAD with
  `scripts/with-slot.sh cargo test`. Note `--lib` skips tests in the `cli` binary; use `--bins`.
- "Disk full" from `mold` in the `default` lane is the RAM tier (`/var/cache/codescout-gate-ram`,
  zram), not the code. Re-run only that lane: `scripts/with-slot.sh cargo nextest run --workspace`,
  then `cargo test --doc --workspace`. Do not delete another session's slot.

## Repoint tools rewrite recorded history (verified)
- `doc move` / `box repoint` rewrote `commit, path` citations and a verbatim quote in
  `docs/evals/rule-tell-*.md`. `scripts/measure/judge.py` reads the document at the CITED commit, so
  the real-documents gate test went red twice (`does not exist at <sha>`, then `positive is not
  verbatim`). Fixed in 7a57442ae by restoring the old path and text. Same class as
  `docs/conventions/parsers-over-a-namespace.md` (corollary for recorded history).
- After any move of a document, run `python3 -m pytest tests/test_measure_judge.py` before the commit.

## Committing on the shared index (verified)
- The hook refuses `git commit -- <paths>` unless you ran four SEPARATE calls: `git add`, 
  `git diff --cached --name-only`, `git diff --cached`, `git commit -- <paths>`. A peer's commit can
  empty the index between calls, so re-check the name list right before the commit.
- Bash (native) is blocked for git here; use `run_command`. `CODESCOUT_INDEX_ACK="-"` did not
  satisfy the guard; it wants the peer's session id.

## Open after this wave (report)
- `call_graph` entry stays open: only the seed `document_symbols` wait is bounded (54ed4fb40 -> 6f02c6583).
  `get_lsp_client`, the 40 s `PROGRESS_CEILING` waits and the tree-sitter fallback are not.
- Rust attribute chunking fix (0f824f852): chunk boundaries only. Whether existing indexes re-chunk
  Rust files without a forced re-index is unknown; no chunker version constant was found by grep.
- Worktree-guard `cd` remedy: line 150 of `claude-plugins/codescout-companion/hooks/git-worktree-guard.mjs`;
  needs an operator choice between deleting the line and adding a PWD caveat.
