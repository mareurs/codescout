---
kind: entry
status: taken
title: symbols answers a bare 0 matches for Type/method when the impl header has generics or a qualified trait path
anchors:
- src/symbol/query.rs sha256:42e564beb423d9945b02bcccdafae8a99a06cd14fdf77a189fbfee39e50d41d1
claimed_by: 97821387-518c-4fff-b9c7-a07bac4fa3ef
created: 2026-12-11
entry_kind: bug
log:
- '2026-12-11 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-11 open -> taken codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-11 edited:claimed_by codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
severity: med
status_since: 2026-12-11
---

**Summary:** `symbols(name="Type/method")`, the form the symbol-navigation guide gives for Rust, answers `0 matches` with no note when the method sits in an `impl` whose header carries generic or lifetime arguments. The agent reads that the method does not exist.

**Symptom:** at `3609cadc1`, three live calls, each answered `0 matches` and nothing else:

| call | the symbol that exists |
|---|---|
| `symbols(name="BuildProvenance/current", path="src/usage/db.rs")` | `impl BuildProvenance<'static>/current` |
| `symbols(name="Scratch/promote", path="src/cli/boxes/scratch.rs")` | `impl Scratch<'_>/promote` |
| `symbols(name="impl Tool for IndexVerify/call")` | the header in `src/tools/semantic/index.rs:468` is `impl crate::tools::Tool for IndexVerify` |

**Reproduction:** run the calls above. A bare `symbols(name="current", path="src/usage/db.rs")` finds the first one.

**Root cause:** `symbol_name_matches` (`src/symbol/query.rs`) matches a query by exact name, a prefix before `<`, `(` or space, a suffix at a boundary, or `segments_match_eliding_qualifiers`. None of them reaches `Type/method` inside `impl Type<'a>/method`: the segment ends in `>`. The doc comment says "No generic tolerance", and two tests assert it (`symbol_name_matches_suffix_at_word_boundary`, `symbol_name_matches_qualifier_elided_in_a_middle_segment` in `src/tools/symbol/tests.rs`). Commit `b2bc8edb0` kept it because it was already asserted; `771d95160` gives no reason. The third call is a different gap: the query writes the trait name unqualified.

**Evidence:** `.codescout/usage.db`, rows from builds that hold `009e374ab`: `BuildProvenance/current` (row 558564) and `Scratch/promote` (row 565511) were bare zeros in real sessions.

**Fix:** not made. It reverses an asserted rule that `edit_code` also resolves by, so it is an operator decision. Candidate: ignore the generic arguments of an `impl` segment when the query segment has none; two impls that then both match become the existing ambiguity error in `edit_code`.

**Tests added:** none.

**Resume:** get the decision, then write the failing test from the table first.

## Now

Fix committed on branch `symbol-generic-impl` (worktree `.worktrees/symbol-generic-impl`), `939d52d2a`, not merged into `experiments`: the operator has not asked for the merge. The operator chose the lenient matcher (2026-12-11).

Verified on that branch: `./scripts/gate.sh --check` exit 0 (FMT, CLIPPY, LEAN, DEFAULT); over MCP with the real rust-analyzer, `BuildProvenance/current` and `Scratch/promote` answer `0 matches` on the installed binary and find the method on the built one, and `Shelf/promote` stays `0 matches` on both.

After the merge: `provenance` with the SHA on `experiments`, then close. The third call of the table (an unqualified trait name against `impl crate::tools::Tool for X`) is not fixed.
