---
kind: entry
status: fixed
title: 'Residuals cannot hold an open question, and revisit_by takes only a date: no question kind, no revisit trigger tied to a decision or an event'
anchors:
- src/cli/boxes/templates/residuals/readme.md sha256:abf5b98c551b91a16f61acc126fd249dd4d460b9a86bce40232b60d5be61f37d
- src/librarian/lifecycle/entry.rs#revisit_due sha256:627c880324e4e3e7b11138eb8fbbfd84f648db58f1f981f88ef68a796e8e6f05
- src/cli/boxes/scratch.rs sha256:e17c5f9641ffa4b3ae683a7957ecf93bf8d3b42b9bc75b99bc99f8dc69f44acd
closed: 2026-12-18
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
- '2026-12-18 open -> fixed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
severity: med
status_since: 2026-12-18
---

**Summary:** A residuals collection made from the `residuals` template has no `question` kind, and the only revisit trigger an entry can carry is `revisit_by: YYYY-MM-DD`. A piece of work left open because it waits for someone's answer, or for a decision or an event, has no faithful place: the agent files it as a `residual` (and the question is lost in the kind) or keeps it in scratch, where it expires after 14 days. Affects every repository that uses the residuals template and the scratch box.

**Symptom:** promoting a scratch `question` entry to a residuals collection is refused:

```
NOT DONE — the entry cannot be created: entry_kind "question" is not declared in the collection readme, use one of the entry_kinds the readme declares; fix each problem named (box `<box>/residuals` declares entry_kinds: residual, limit, deferred)
```

The refusal names no next step that keeps the entry a question (no kind mapping, no `--kind` override on `promote`), so the agent re-files it by hand with `add --kind residual` and closes the scratch entry: three calls for one move, and the entry no longer says it is a question.

**Reproduction:** (codescout `b7b319adb`)
1. `codescout box scratch add --kind question --title "Keep X or move it to its own kind?"`
2. `codescout box scratch promote <entry> --to <a residuals collection whose readme does not list question>`
3. The refusal above.

**Root cause (measured by reading, not by a test):**
- `src/cli/boxes/templates/residuals/readme.md` declares no `entry_kinds`; each repository's residuals readme lists its own, and none of the template's text mentions a question. The root ledger template does carry `question`, so the kind exists in the system but not where work-left-open lives.
- `revisit_by` is a date only: `src/librarian/lifecycle/entry.rs` `revisit_due(class, revisit_by, today)` compares a date with today; `block <entry> '{"fields":{"revisit_by":"YYYY-MM-DD"}}'` is the only waiting form the template teaches. An ADR body can say **Revisit-when:** in prose (adr template), but nothing reads it.

**Wanted (a design proposal, not decided):**
1. A `question` kind the residuals template declares: the entry says who must answer, the options, and what the answer changes.
2. A revisit trigger richer than a date, e.g. a `revisit_when` field that takes one of: a date (today's `revisit_by`), an entry key (`revisit when <key> closes / changes status`), or an event phrase the hot view shows verbatim. The hot view and `codescout box` flag it when the trigger fires (a cited entry reached a terminal status, the date passed), as `revisit_due` does today for a date.
3. `scratch promote` either maps a kind the target lacks (question → the target's nearest declared kind, saying so) or accepts `--kind`, so one call moves the entry.

**Scope when this is worked:** also review how the boxes are used and the box core (`src/cli/boxes/`, `src/librarian/lifecycle/`) for what should be refactored or simplified now, and read the open entries of `quality/frictions` that concern box verbs (promote, close, add refusals, kind and status checks): fold the ones this change can close into it, and file the rest as their own entries. Report what was reviewed and what was left.

**Evidence:** the refusal text above, quoted from a session on 2026-12-18; the template file and `revisit_due` read at `b7b319adb`.

**Measured (2026-12-18, at `cd58e9f18`):**
- Reproduced in a fresh repository with the claude-plugins residuals readme: the refusal above, word for word. The refusal does not name `--kind`.
- Correction: `promote` takes `--kind K` since `2d9526287` (2026-12-14). `promote <e> --to runtime/residuals --kind residual` moves the entry in one call, exit 0. Point 3 of Wanted is only the hint in the refusal.
- No residuals collection in the umbrella declares `question` (codescout: residual, measurement, finding, script, decision; the sibling repository of the symptom: residual, limit, deferred; two more siblings: residual). The root ledger `runtime/runtime` declares `question` in codescout and in two sibling repositories; `PROMOTE_TARGETS` (`src/cli/boxes/scratch.rs:72`) gives `question` no default target.
- Demand: 3 of 641 scratch entries on this machine (created 2026-12-06 to 2026-12-18; older boxes expired) are `question`: 1 real (session 6f8626b7 in the sibling repository of the symptom, filed there by hand as a residual), 1 a hypothesis to check, 1 my reproduction. `usage.db` of codescout and of that sibling: 1 real promote refusal for a kind (2026-12-18 09:39).
- Questions hide in `blocked`: 10 of the 14 blocked entries in codescout say "Waits on the operator" (all 10 in `runtime/context-migration`, each with the same picked `revisit_by` 2027-01-15). The other blocked entries wait on an event (a Windows host, a macOS lane, 20 Codex episodes); 2 say their date was picked by the session. None waits on another entry to close.
- Triggers in prose: 29 of 40 ADRs have **Revisit-when:**; the 28 filled ones are event phrases (a measurement, a second user, a tool change), none a date and none an entry key.
- `revisit_by` is read as a date in 37 source files under `src/`: a change of its type reaches all of them.
- 29 live frictions of `quality/frictions` concern box verbs (11 fixing, 18 inbox); `2026-12-17-box-add-ignores-revisit-by-and-edit-refuses-revisit-by-on` (fixing, `11b07c27d`) is the closest. Not read one by one yet.

**Fix:** partial, `da6181f8b` (2026-12-18). Point 1 is met by the root ledger, not by a new kind in the residuals template: `question` joins `PROMOTE_TARGETS` (`src/cli/boxes/scratch.rs`) with the target `runtime/runtime`, whose template declares it, so `scratch promote <q>` with no `--to` files it there, and the root view sweep promotes an open question of a dead session there in place of letting it expire. Point 3: a promote refused for a kind the target does not declare adds one line, `promote <key> --to <to> --kind a|b files it there as that kind`, plus `; with no --to it goes to <default>` when the default target declares the kind (JSON: key `hint`). Point 2: `revisit_when` (branch `revisit-when`, spec `docs/superpowers/specs/2026-12-18-revisit-when-design.md`, design (c) chosen by the operator): a blocked or deferred entry is valid with `revisit_by` or `revisit_when: <event>`; with only the event it falls due on `status_since + stale_after` (else 90 days), one date from `entry::revisit_date` read by the hot view, `check`, `show` and ranking; `add --revisit_when`, `edit`/`block` JSON and the doc tool take it; an event given without a date replaces the stored date. An entry-key trigger was not added: `cited_target_closed` already fires when a cited entry closes. The derived catalog gets no column (no reader). Not done: the companion start text (claude-plugins `scratch-pointer.mjs`) still names only `friction` and `residual` as promoted, which stays true; the 29 box-verb frictions are not read one by one.

**Tests added:** `promote_with_no_to_files_a_question_in_the_root_ledger`, `a_kind_the_target_does_not_declare_is_refused_with_the_kind_flag_and_the_default` (a hand mutation that names a default which does not take the kind fails it), `the_root_view_promotes_an_open_question_of_a_dead_session_to_the_root_ledger`, and a question case in `a_missing_default_collection_leaves_the_entry_open`. For point 2: `revisit_date_takes_the_written_date_then_the_backstop`, `an_entry_waiting_on_an_event_falls_due_after_stale_after`, `revisit_due_names_the_phrase`, `blocked_to_deferred_keeps_revisit_when_and_leaving_removes_both_keys`, `reblocking_with_revisit_when_replaces_a_past_stored_date`, `show_names_the_event_an_entry_waits_on`, `a_revisit_when_flag_is_read_as_the_field_and_says_so` and 16 more; a hand mutation of the backstop fails two of them. Gate green on the worktree (FMT, CLIPPY, LEAN, DEFAULT exit 0; Python 3489 passed).

**Resume:** none for this bug. Offered separately: re-block the 10 `runtime/context-migration` entries on their event (`revisit_when`) in place of the picked date 2027-01-15. The 29 box-verb frictions are not read one by one.
