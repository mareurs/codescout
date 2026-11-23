---
kind: entry
status: fixed
title: The adr box refuses revisit_by on a proposal, which its own check then requires (F4)
closed: 2026-11-23
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 open -> fixed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
status_since: 2026-11-23
---

**Summary:** The `adr` box cannot hold a proposal that passes its own check. Its readme says a `proposal` "needs `revisit_by`", and `check.py` reports F4 for a proposal with none, but the readme declares `proposed: open`, and the core accepts a `revisit_by` only on a status of class `blocked` or `deferred`. So every proposal is refused with a `revisit_by`, or filed without one and reported by F4. The same rule refuses a `revisit_by` on an `accepted` decision; that part is by design, not a defect: a decision takes no `revisit_by`, and it carries its trigger in `**Revisit-when:**`. Affected: whoever files a proposal (Task 5 of the ADR-box plan could not file the gate-build-cache proposal).

**Symptom:** `codescout box adr add --title "probe proposal revisit" --kind proposal --status proposed --text body - '{"fields": {"revisit_by": "2026-12-07"}}'` prints:
`NOT DONE — the entry cannot be created: status "proposed" takes no revisit_by date, remove revisit_by; fix each problem named (box `adr` declares statuses: accepted, adopted, dropped, proposed, superseded)`.
With `revisit_by` at the top level of the JSON instead: `NOT DONE — `revisit_by` is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields`.

**Reproduction:** At `d0537365982b62c1d6bf8deeec6a7dca62b96375`, run the command above in the main checkout (it is refused, so nothing is written). Filing the same proposal without `revisit_by` and running `codescout box adr check` gives `F4 <key>: a proposal needs a `revisit_by` date; set it with `edit``, and `edit` reaches the same core rule.

**Root cause:** The box readme and its template declared `proposed: open`, and the core refuses a `revisit_by` on an `open` status: `src/librarian/lifecycle/schema.rs:36-39` (`StatusClass::needs_revisit` is true only for `Blocked` and `Deferred`), refused at create by `src/librarian/lifecycle/write.rs:646-648` with the message of `:41`. Check finding F4 (`.codescout/scripts/adr/check.py:258-260`) requires a `revisit_by` on every proposal that is not terminal, so a proposal could not satisfy both. The core's rule is right; the status class in the template was wrong. What stays true: an `accepted` decision takes no `revisit_by`, by design, and a decision whose premise ends at a known event (the artifact-identity cutover, for one) names that event in `**Revisit-when:**`. Measured by the two refusals above.

**Evidence:** The two refusals quoted under Symptom, both from the session that migrated the ADRs on 2026-11-23.

**Fix:** `a153e658a` (`experiments`): `proposed` is class `deferred` in `.codescout/templates/adr.md` and in the readme frontmatter of `docs/trackers/ledgers/adr/`, with the template test, the spec and the plan changed to match. `codescout box adr` now lists `proposed (deferred)`.

**Tests added:** `tests/test_box_adr_template.py` (in `a153e658a`) asserts `"proposed": "deferred"` and that `proposed` is the only `deferred` status; it passes (6 passed). No test files a proposal through the door with a `revisit_by`: `add` has no dry run, and a real `add` would leave an entry.

**Resume:** File the gate-build-cache proposal with `--status proposed` and a `revisit_by` under `fields` (a draft body is in the Task 5a report of the ADR-box plan).

## Fix provenance

- **SHA:** a153e658a (experiments)
- **patch-id:** 59f3e195abff9b83d1a3c6bf62287c3348608a9f

## Closed

Fixed by a153e658a: `proposed` is class `deferred` in the adr template and readme, so a proposal can carry the `revisit_by` that check F4 requires. Verified by `codescout box adr` (`proposed (deferred)`) and tests/test_box_adr_template.py (6 passed). A refused `revisit_by` on an `accepted` decision is by design.
