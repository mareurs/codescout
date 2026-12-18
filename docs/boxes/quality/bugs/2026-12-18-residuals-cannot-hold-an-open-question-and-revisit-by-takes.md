---
kind: entry
status: open
title: 'Residuals cannot hold an open question, and revisit_by takes only a date: no question kind, no revisit trigger tied to a decision or an event'
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
severity: med
status_since: 2026-12-18
anchors:
- src/cli/boxes/templates/residuals/readme.md sha256:abf5b98c551b91a16f61acc126fd249dd4d460b9a86bce40232b60d5be61f37d
- src/librarian/lifecycle/entry.rs#revisit_due sha256:627c880324e4e3e7b11138eb8fbbfd84f648db58f1f981f88ef68a796e8e6f05
- src/cli/boxes/scratch.rs sha256:e17c5f9641ffa4b3ae683a7957ecf93bf8d3b42b9bc75b99bc99f8dc69f44acd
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

**Fix:** not started.

**Tests added:** none yet.

**Resume:** decide the shape of `revisit_when` (field type, how a cited key is resolved, what the hot view prints), then add the kind to the template and the trigger to `revisit_due` with tests.
