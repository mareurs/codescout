---
kind: entry
status: fixed-verified
title: derived-index refusal names one exact .gitignore line and does not say that a broader pattern such as .codescout/* does not count
closed: 2026-12-21
created: 2026-12-21
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-12-21 inbox created codescout:e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4'
- '2026-12-21 inbox -> fixing codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 fixing -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4
severity: low
status_since: 2026-12-21
tool: box
---

**Observed:** In a consumer repository (codescout 0.15.0 built from `experiments`), `doc(move)` and `codescout box <collection> edit ...` refused with `NOT DONE — this checkout has not opted in to the derived index ... commit the line /.codescout/derived.db* in .gitignore, then repeat the call`. The root `.gitignore` already held `.codescout/*`, so the derived database was in all likelihood already ignored. After the exact line `/.codescout/derived.db*` was committed on its own, the same `box edit` worked. `doc(move)` also printed a destructive-shape warning before the refusal, so the reader saw two reasons for one cause.

**Cause (read, 2026-12-21):** the opt-in is deliberately the committed line, not what git ignores (`derived_checkout` / `guard::opted_in`, doc comment in `src/librarian/tools/mod.rs`: libgit2 ignore rules also read `info/exclude` and global excludes, so two clones could disagree). The refusal text (`not_opted_in_refusal` + `opt_in_remedy`, `src/librarian/tools/mod.rs` ~L808-830) names the line but not that rule, so an agent that sees a broader pattern already ignoring the file reads the refusal as wrong.

**Status at 0.15.0:** still shows (source read; the remedy text is unchanged).

**Fix wanted:** say in the remedy that only this exact line at `HEAD` counts and a broader pattern such as `.codescout/*` does not; or accept a committed pattern that matches `.codescout/derived.db`.

**Recovery:** the operator was asked, the line was added and committed alone; one extra commit and two refused calls.

Promoted from a consumer repository's frictions box (filed there 2026-11-27).

## Now

Fixed in `ff6d7e240` (`patch-id` `08880771b5ed197962ad15aa5d44eb1175a0628f`) on `fix/wave-e`: `opt_in_remedy()` and `members_remedy()` in `src/librarian/tools/mod.rs` now state that only the exact line `/.codescout/derived.db*` committed at `HEAD` counts and broader patterns such as `.codescout/*` do not. Verified by targeted unit tests (623/623 passed, including new `a_broader_gitignore_pattern_does_not_opt_in_and_the_refusal_says_so`) and `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Awaiting `./scripts/rb.sh` rebuild and live replay before closing as `fixed-verified`.

## Closed

Fixed in `1f18709ee` (`patch-id` `08880771b5ed197962ad15aa5d44eb1175a0628f`) and live-verified on rebuilt `target/release/codescout` (`2026-12-21 22:51:08`) in a scratch git repo whose committed `.gitignore` held `.codescout/*` (without `/.codescout/derived.db*`): `codescout box --project <dir> new adr k/c --title T` exited 2 and printed `commit the exact line \`/.codescout/derived.db*\` in its root \`.gitignore\` (only that exact line at \`HEAD\` counts; a broader pattern such as \`.codescout/*\` does not), then repeat the call`. CLI behavioral friction; verified by live replay rather than a usage.db error-rate probe.
