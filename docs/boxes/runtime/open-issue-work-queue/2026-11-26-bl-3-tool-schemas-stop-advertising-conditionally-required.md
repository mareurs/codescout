---
kind: entry
status: done-archived
title: 'BL-3: Tool schemas: stop advertising conditionally-required params as optional'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-3
**Task:** Tool schemas: stop advertising conditionally-required params as optional
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-15-conditionally-required-params-advertised-optional]]
**Next:** Class A DONE 2026-08-16 (1a54b5a6, extended by 6ba720bc); Class B DONE same day (c057ff5a + ab94c33f). Scout widened Class A twice: edit_code.new_name had the same defect unfiled, and artifact_event carries it on payload keys per kind — 9 fields across 7 kinds, closing [[2026-08-15-tool-usage-investigation:TU-9]]. Runtime messages left byte-identical throughout so normalize_err_family keeps classifying both families. Class B needed a second commit because live verification caught what its own tests could not: require_topic_param held a private copy of the generic hint, so memory(action="read") still emitted it while memory(action="recall") on the same tool showed the new one — a test written to the shared helper cannot see a call site that bypasses the helper. STILL OPEN, recorded in the archived bug's Resume: (a) Class C leniency — accept a one-sided line range; (b) the serde half of Class B — a bare `missing field 'X'` (artifact(update) without patch) names the field but not the action, and needs error mapping in the librarian adapter, not the shared params helper.

### BL-3 — Tool schemas: stop advertising conditionally-required params as optional
**done**
