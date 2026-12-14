# Task 1 report: context-miner guide

Status: DONE_WITH_CONCERNS (see Concerns).

## What I did
- RED first: added `prompts::tests::context_miner_guide_carries_its_contract_within_its_size_cap` and changed the expected list in `public_topics_are_registered_and_the_guard_topic_stays` to `["box","scribe","context-miner"]`.
  - `scripts/with-slot.sh cargo test --lib prompts::tests::context_miner_guide` -> FAILED, `panicked at src/prompts/mod.rs:3201:64: context-miner has a body`.
- Wrote `src/prompts/guides/context-miner.md` verbatim from the brief (6 `@seg`s).
- Registered: `GUIDE_TOPICS`, `PUBLIC_GUIDE_TOPICS`, `PULL_ONLY_GUIDE_TOPICS` (with the brief's reason), `topic_body`, the `prompt_file!` list. Added a row to `docs/manual/src/tools/get-guide.md`.
- GREEN: `cargo test --lib prompts::` -> 200 passed, 0 failed; `every_guide_topic_is_triggered_xor_declared_pull_only` -> ok; the new test -> ok.
- `./bundled/fmt-mine.sh --check` flagged one assert_eq! layout in my edit; fixed by hand (the non-check mode refused, peer state); check is clean after.
- Step 6: composition graph entries. Read both readmes; entry shape taken from an existing fragment and surface.
  - 1 context-map `surface` (reader `the context-miner agent`), anchored at the whole guide file.
  - 1 composition `feature` ("The prompt gives the context-miner agent its job: a cited brief from what the project knows"), not in the brief; needed because each fragment must `**Provides:**` a feature or `check` names it.
  - 6 composition `fragment`s, each `--anchor src/prompts/guides/context-miner.md#@miner-<seg>`, Part of the surface, Provides the feature.
  - `composition check`: no findings. `context-map check`: no findings (after the reaffirm below).
- The existing context-map surface "A model reads a guide and its hint..." went suspect (anchors `topic_body`, `GUIDE_TOPICS` changed by my edit). Re-read it: still true. Refreshed `:785` -> `:792`, `reaffirm` with a reason.

## Commits
- `6a86e3dea feat(prompts): context-miner guide, served by get_guide` (guide, mod.rs, get-guide.md; staged by path, diff read, pathspec commit).
- Box verbs auto-commit each entry (readme `commit: new-entries`): surface `277e8dace`, feature `74d8164c2`, fragments `c4181f5a5` `533907a31` `8a6017e08` `10dd71951` `2b0caee29` `93d41d46b`.
- `8854c98ad docs(trackers): context-engineering/context-map: reaffirm the guide-delivery surface after the context-miner topic`.

## Concerns
1. The brief had one commit, with box entries after. Anchors need a committed file (`box add` refuses an untracked one), so the guide commit had to come first; the entries then commit themselves. Result: 3 kinds of commit instead of one.
2. Extra `feature` entry (see above), no `Requires` edges between fragments (brief did not specify).
3. Full gate (`scripts/gate.sh`, clippy, nextest all) not run; only `prompts::` + the server guide test + fmt check. The `fmt` edit after GREEN was layout-only.
4. Guide is within the 4,000 B cap (test passes); `docs/manual` row added though the topic is pull-only.

Files: /home/marius/work/claude/codescout/src/prompts/guides/context-miner.md, /home/marius/work/claude/codescout/src/prompts/mod.rs, /home/marius/work/claude/codescout/docs/manual/src/tools/get-guide.md, docs/boxes/context-engineering/{composition,context-map}/.

## Fix round 1: public topic list grew

Cause: `src/tools/guide.rs` and `src/server.rs` held hand-kept copies of the public list; my first pass ran only `prompts::`.

Changes (commit `0463a3d19 fix(get_guide): list the context-miner topic ...`):
- `src/tools/guide.rs`: `context-miner` summary in the no-arg listing; the tool `description()` now names it; five tests updated to `box, scribe, context-miner` (the hint text itself comes from `PUBLIC_GUIDE_TOPICS.join(", ")`, so no other production string changed).
- `src/server.rs:16774`: `a_subagent_cannot_fetch_the_internal_full_opener` asserted `available topics: box, scribe`; updated (a seventh breakage the review did not list).
- Grep of src/, tests/, docs/manual, .codescout/system-prompt.md, scripts/, bundled/ for other copies of `box, scribe` / `["box","scribe"]`: none left. `iron-laws-detail.md:287` ("Name public topics (`box` or `scribe`) when the task needs them") left unchanged on purpose: the miner guide is delivered by a hook, a parent does not name it in a brief.

Commands and output:
- `scripts/with-slot.sh cargo test --lib tools::guide` -> `test result: ok. 82 passed; 0 failed` (before: 6 failed).
- `scripts/with-slot.sh cargo test --lib prompts::` -> `ok. 200 passed; 0 failed`.
- `scripts/with-slot.sh cargo test --lib server::` -> `ok. 413 passed; 0 failed`.
- `./bundled/fmt-mine.sh --check` -> clean.
- Whole `cargo test --lib`: 13048 passed, 1 failed: `tools::symbol::references_settle_tests::a_wait_that_ran_out_makes_no_call_hierarchy_calls` (references_settle_tests.rs:619). It is in `src/tools/symbol/`, where peers have uncommitted work (`edit_code.rs`, `tests.rs`); I touched nothing there and did not investigate further.
