---
kind: entry
status: partial
title: 'A-49: tracker-conventions guide: a direct get_guide overflowed the harness, so the guide never arrived'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-49
**Date:** 2026-11-11
**Artifact:** src/prompts/guides/tracker-conventions.md
**Gap:** A direct get_guide("tracker-conventions") returned 56.6 KB (guide body 55,261 B). The harness saved the result to disk and showed the model a 2 KB preview, so the guide did not arrive. get_guide("librarian") (25,195 B) came back inline in the same session. Auto-injection was never affected: the guide declares serves: sections of at most 2.5 KB. Cause: derivations, incident history and doctor-check rationale sat beside the rules.
**Move:** Subtract, keep the rules and point to the duplicates. Three passes, 55,261 B to 21,928 B. Every heading, every serves: line and every test-pinned section opener is unchanged. Text that docs/issues/_TEMPLATE.md, docs/RELEASE.md, the manual concept pages, cross-machine-catalog-resume.md, the move response's stage_hint and the entry_defined_twice finding already state became an idea plus a pointer. The removed wording is stored verbatim, under the guide's headings, in docs/conventions/tracker-conventions-derivations.md (blob 8df4fd692a). WRITE_CEILING_* and WRITE_FLOOR_APPEND_ENTRY re-measured. The floor on the guide's size comes from the section-grain test: each call delivers under a quarter of the whole guide, and the append_entry group is the largest.
**Prediction:** After a server rebuild, get_guide("tracker-conventions") returns inline, not as a persisted-output preview. If it is still saved, cut further: 25,195 B is the only size known to arrive inline. Behaviour: agents follow the bug-close, archive and entry-id rules as before. That second claim is UNVERIFIED (N=0 graded examples); only structural tests ran (routing, pinned tokens, byte ceilings, 8,710 lib tests).
**Confidence:** medium: the failure was observed directly; the harness threshold between 25 KB and 56.6 KB is undetermined; behaviour is unmeasured
**Outcome:** size held: after the final rebuild a direct get_guide returned the full 21,928 B inline (2026-11-11); gate green except clippy --features local-embed (host OpenSSL 4.1.0 vs openssl-sys 0.9.112, unrelated); behaviour unverified (N=0)

## A-49 — tracker-conventions guide: a direct get_guide overflowed the harness, so the guide never arrived

**Valid:** dated 2026-11-11

**Status:** shipped; size prediction HELD (2026-11-11). The 29,942 B version and the final 21,928 B version each returned inline, in full, from a direct `get_guide("tracker-conventions")` on a rebuilt server. Gate: Python 1,827 passed, formatting, both `nextest` lanes and `clippy --no-default-features` green; `clippy --features local-embed` red for a host reason (system OpenSSL 4.1.0, which `openssl-sys 0.9.112` rejects), unrelated to this change. The behaviour claim is UNVERIFIED (N=0).

**Symptom:** a direct `get_guide("tracker-conventions")` returned 56.6 KB (body 55,261 B). The harness saved the result to `tool-results/*.json` and the model saw a 2 KB preview. `get_guide("librarian")` (25,195 B) returned inline in the same session, so the base arm shows the failure. Auto-injection was never affected: the guide declares `serves:` sections of at most 2.5 KB.

**Read-as-stranger gap:** the file mixed rules an agent acts on with derivations, incident history and doctor-check rationale. Nothing bounded its size except tests on each served section.

**Decoration cut:** rationale, restated rules, field tables, file-type lists, and every passage that another page already states (`docs/issues/_TEMPLATE.md`, `docs/RELEASE.md`, the manual concept pages, `cross-machine-catalog-resume.md`, the `move` response's `stage_hint`, the `entry_defined_twice` finding). The guide went from 55,261 B to 21,928 B in three passes. **Kept:** every rule, every heading, every `serves:` line and the section openers that server tests pin as proof of delivery. The removed wording is stored verbatim, under the guide's headings, in `docs/conventions/tracker-conventions-derivations.md`; the pre-cut text is blob `8df4fd692a`.

**Eval status:** behaviour absent (N=0 graded examples). Structure present: the library tests and six integration tests pass. The cut found one kind of coupling: tests that pin the first words of a section.

**Limit:** each call must deliver under a quarter of the whole guide (`tracker_write_shapes_ship_their_sections_and_only_theirs`). After the third pass `append_entry` delivers about 5.4 KB, so the whole guide cannot go much below 22 KB without shrinking that group too.

**Recommended next move:** none open for size. For behaviour, run a model eval of the bug-close, archive and entry-id rules against the pre-cut blob `8df4fd692a`.

**Prediction (held for size):** a direct fetch is inline. It was inline at 29,942 B and at 21,928 B. Agents follow the bug-close, archive and entry-id rules as before: not tested.

**Confidence:** medium. The harness threshold lies between 29.9 KB (inline) and 56.6 KB (saved) and is not pinned further.
