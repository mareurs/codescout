---
kind: entry
status: fixed-verified
title: box check does not flag a [[key]] on a Rests on line that resolves to no entry
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:ea917d3d-8f7c-4625-b8b4-cc837616ca48'
- '2026-12-18 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: ea917d3d-8f7c-4625-b8b4-cc837616ca48
severity: low
status_since: 2026-12-18
tool: codescout box check
---

**Reproduction:** in a collection whose entries carry `**Rests on:** [[...]]` lines, append a nonexistent key (`[[zz-bogus-key]]`) to one entry's Rests on line and run `codescout box <box/collection> check`. The findings are byte-identical to the run before the edit (diff empty, same exit code).

**Cost:** a caller who uses `check` to verify new cross-collection links (for example links from design entries to a goals collection) gets a clean result that proves nothing; the links have to be verified with a separate script.

**Fixed in 14d6010dd (not the wanted dangling-key finding, by design):** the scope line of check now says a [[key]] of this repository is not checked and names `codescout call librarian '{"action":"link_scan"}'`, which already reports dangling keys (counts.dangling) and rests_on_unresolvable. A second checker inside box check would be a second way (IRON LAW A).

**Wanted:** `check` reports a Rests on key that resolves to no entry in the project (or names the scope it does check).

## Now

Triage 2026-12-18: 14d6010dd is in HEAD: box check says 'Not checked: that a [[key]] of this repository names an entry' and points to librarian link_scan, which reports dangling keys. A second checker inside check is not planned (IRON LAW A). Waits on a friction-probe re-measurement for fixed-verified.

## Closed

Re-measured 2026-12-18 on a binary built by ./scripts/rb.sh at 19:01 UTC from experiments (contains 14d6010dd): `codescout box quality/frictions check` opens with the scope line plus "Not checked: that a [[key]] of this repository names an entry; codescout call librarian '{"action":"link_scan"}' lists the ones that name none." The named command ran earlier the same day and reported counts.dangling 35 for this repository, so the pointer leads to a working list. Limit: this checks the text and the pointer, not that an agent reads the line; the friction asked for a flagged key and the answer is a stated scope by design (a second checker would be a second way).
