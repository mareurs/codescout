---
kind: entry
status: done
title: A plan and its spec claimed three things the code contradicts
closed: 2026-12-17
created: 2026-11-12
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-2 — A plan and its spec claimed three things the code contradicts

**Valid:** dated 2026-11-12

**Observed:** I wrote the lifecycle-cleanup spec (`f01327c4f92f9a72`) and plan (`011a4f5022eea4c0`) after reading `LifecycleTree::build`. An Opus plan review then found three places where the text disagreed with the code. I checked each one myself.

- The spec said that when the first readme of a folder is broken, "the collection fails as it does today". It does not. A broken first readme pushes a `Frontmatter` or `Schema` problem and inserts the folder into `failed`, but a later good readme still reaches `collections.entry(dir).or_insert(..)`, builds the collection, and its entries get every entry check. The change in Task 1 therefore alters existing output.
- The plan's first check test expected one `CollectionInvalid` finding for two good ledger readmes. `testkit::LEDGER` declares `review_every: 30d` and the kept collection has no entry, so `check_collection` also emits `LedgerQuiet` (`(None, _) => true`). A correct implementation would have failed that test.
- Task 4 said the locale test "cannot be shown failing against a German git". On this machine git's German catalog is installed: `LANGUAGE=de LANG=en_US.UTF-8 git -C / rev-parse --show-toplevel` prints `Schwerwiegend: Kein Git-Repository ...`, and `LC_ALL=C` makes git ignore `LANGUAGE`.

**Cost:** each would have cost at least one implementer retry; the first would also have shipped an undisclosed behaviour change.

**Resolution:** spec and plan rewritten and committed as `a8475d2a9`. Ruling R1 in the SDD ledger names the behaviour change for the operator.

**Cause:** I described what `build` does for the usual case (a good first readme) and did not trace the broken-first path I had already read.

**Index row:** | F-2 | 2026-11-12 | med | stale-claim | mitigated | **A plan and its spec claimed three things the code contradicts** — "as it does today", a one-finding expectation, and "cannot be shown failing" |

## Closed

Swept 2026-12-17 (D16). Commit a8475d2a9 (spec and plan) is in HEAD.
