---
kind: entry
status: open
title: The adr box refuses revisit_by on a proposal, which its own check then requires (F4)
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
status_since: 2026-11-23
---

**Summary:** The `adr` box cannot hold a proposal that passes its own check. Its readme says a `proposal` "needs `revisit_by`", and `check.py` reports F4 for a proposal with none, but the readme declares `proposed: open`, and the core accepts a `revisit_by` only on a status of class `blocked` or `deferred`. So every proposal is refused with a `revisit_by`, or filed without one and reported by F4. The same rule refuses a `revisit_by` on an `accepted` decision, so the design's "an `accepted` decision with a `revisit_by` in the past" cannot occur either. Affected: whoever files a proposal (Task 5 of the ADR-box plan could not file the gate-build-cache proposal).

**Symptom:** `codescout box adr add --title "probe proposal revisit" --kind proposal --status proposed --text body - '{"fields": {"revisit_by": "2026-12-07"}}'` prints:
`NOT DONE — the entry cannot be created: status "proposed" takes no revisit_by date, remove revisit_by; fix each problem named (box `adr` declares statuses: accepted, adopted, dropped, proposed, superseded)`.
With `revisit_by` at the top level of the JSON instead: `NOT DONE — `revisit_by` is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields`.

**Reproduction:** At `d0537365982b62c1d6bf8deeec6a7dca62b96375`, run the command above in the main checkout (it is refused, so nothing is written). Filing the same proposal without `revisit_by` and running `codescout box adr check` gives `F4 <key>: a proposal needs a `revisit_by` date; set it with `edit``, and `edit` reaches the same core rule.

**Root cause:** `src/librarian/lifecycle/schema.rs:37-39` (`StatusClass::needs_revisit`) is true only for `Blocked` and `Deferred`. `src/librarian/lifecycle/write.rs:646-648` (create) and `:342-344`, `:426-428` (status change and revisit set) refuse a `revisit_by` when the status class does not need one. `docs/trackers/ledgers/adr/readme.md:21-22` declares `proposed: open` and `accepted: open`. `.codescout/scripts/adr/check.py:258-260` (F4) requires `revisit_by` on a proposal that is not terminal. The design (`docs/superpowers/specs/2026-11-23-adr-box-design.md`, § The template and § Check finding 4) asks for both, and the core's rule makes them contradict. Measured by the two refusals above.

**Evidence:** The two refusals quoted under Symptom, both from the session that migrated the ADRs on 2026-11-23.

**Fix:** Not made. Either the readme declares `proposed` with class `deferred` (the class whose entries must carry `revisit_by`), after checking what `decisions`, the hot view and `check.py`'s F1 and F4 do with a `deferred` proposal; or F4 and the readme drop the `revisit_by` requirement and a proposal carries its trigger in `**Revisit-when:**` only. The readme is at its byte budget, so a change of its text must stay within 2,000 bytes.

**Tests added:** None. A test in `tests/test_box_adr_check.py` that files a proposal through the door with `--status proposed` and a `revisit_by`, then runs `check`, would red today.

**Resume:** The operator picks one of the two fixes; then file the gate-build-cache proposal (a draft body exists in the Task 5a report of the ADR-box plan).
