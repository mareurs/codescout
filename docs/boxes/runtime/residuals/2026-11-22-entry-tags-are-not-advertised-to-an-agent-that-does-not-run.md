---
kind: entry
status: done
title: 'Entry tags are not advertised to an agent that does not run box help: the server-instructions sentence did not fit its reserve'
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: docs/superpowers/plans/2026-11-22-box-entry-tags.md Task 7
status_since: 2026-11-27
---

**What is open.** The operator wants every agent to learn, once per session and without the name of any box, that box entries can carry tags, that `list` and `find` filter on them with `--tag`, and that a tag is created by using it. Today only `codescout box help list` and `codescout box help find` say so (commit `9cea3aba5`, fixed in `b11d43bbb`). An agent that never runs `help` does not learn it.

**Where it came from.** Task 7 of `docs/superpowers/plans/2026-11-22-box-entry-tags.md`, from `docs/superpowers/specs/2026-11-22-box-entry-tags-design.md`, step 8.

**Why it is not done.** A sentence of 146 characters in `src/prompts/source.md` (the `server_instructions` slice) left 29 characters free in `prompts::redesign_invariants::the_tier_split_leaves_real_headroom_in_the_persistent_channel`, which needs 120 (worst case: worktree banner present). The slice had room for about 55 characters, not the 200 bytes the spec assumed. The box card is at 798 of 800 bytes (`the_card_is_at_most_800_bytes_and_names_every_core_verb`), so it has no room either.

**What would close it.** One of:
- Spend the last ~53 characters of the slice reserve on a short sentence, for example "Box entries carry tags: `list`/`find` take `--tag T`." (53 characters; leaves the test at its limit, so any later growth of the slice breaks it).
- Shorten a line of the slice to make room for the full sentence.
- Put the sentence on the box card once `feat/default-box-20261122` publishes the card once per session (`CARD_TOPIC = "box-core"` there), and make room on the card.

Then add a test that the sentence is in the slice, does not name the frictions box, and keeps the headroom test green.

**Deferred minors of the same review** (each a few lines; none blocks): `find --meaning q --tag x` refuses with "quote the query" (the wrong advice); the literal text `--tag` can no longer be searched by `find` and the refusal does not say so; `set_tag` accepts `--all` as the tag word; no test for `--tag` given twice; no test that archived entries count in the core tag drift; the trailing-`s` rule flags `io`/`ios`.

## Closed

Fixed 2026-11-27: the box card carries one sentence on tags (list/find take --tag T), printed once per session, naming no box. The card measures 1140 of 1150 bytes; the trims it needed are '[--hidden]' on the add and edit lines and 'names files' on the Exit 1 line. A follow-up remains: the doc comment of CARD says 894 bytes, which is wrong.
