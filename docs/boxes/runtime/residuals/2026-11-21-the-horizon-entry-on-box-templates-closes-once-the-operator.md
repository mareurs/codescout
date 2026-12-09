---
kind: entry
status: done
title: The horizon entry on box templates closes once the operator has made a second box from worklog
closed: 2026-11-27
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: docs/boxes/knowledge/horizon
status_since: 2026-11-27
---

**Open.** The horizon entry `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names` says what a box template is. Box templates are built, but only `worklog` exists, and only the live run of Task 5 made a box from it (in a scratch repository, never committed).

**What would close it.** The operator makes a real second box from `worklog` (`codescout box new worklog <key> --title "<title>"`, then the printed commit line) and then closes the horizon entry. The rule behind it: a template is proven by two instances, and this one has had no real one yet.

## Closed

Verified 2026-11-27. The real second box from `worklog` exists: `recon` (`docs/boxes/codescout/recon/readme.md`, `template: worklog`), committed in `e8efb48f0` on 2026-11-24. The usage ledger (`usage.db`, session ef7129b4, 2026-11-24 00:38:52) holds the call `codescout box new worklog recon --title "Reconnaissance log" --exit-when "the repository stops using reconnaissance"`, so it came from `box new` and not from a hand-written copy. It has no `template_version` because that field arrived with the template-bundles plan later the same day. The first instance was the scratch run of Task 5. What stays with the operator: nothing. Correction of 2026-11-27: the horizon entry `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names` was already `superseded` on 2026-11-24 by `docs/superpowers/specs/2026-11-24-box-template-bundles-design.md`, the same day `recon` was made, so no closing step was left. This entry's own "What would close it" was stale when it was read.
