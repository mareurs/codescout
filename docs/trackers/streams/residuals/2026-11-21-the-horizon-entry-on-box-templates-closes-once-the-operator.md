---
kind: entry
status: open
title: The horizon entry on box templates closes once the operator has made a second box from worklog
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/trackers/ledgers/horizon
status_since: 2026-11-21
---

**Open.** The horizon entry `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names` says what a box template is. Box templates are built, but only `worklog` exists, and only the live run of Task 5 made a box from it (in a scratch repository, never committed).

**What would close it.** The operator makes a real second box from `worklog` (`codescout box new worklog <key> --title "<title>"`, then the printed commit line) and then closes the horizon entry. The rule behind it: a template is proven by two instances, and this one has had no real one yet.
