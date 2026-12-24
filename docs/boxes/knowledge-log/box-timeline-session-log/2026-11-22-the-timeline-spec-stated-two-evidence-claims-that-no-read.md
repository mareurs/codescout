---
kind: entry
status: mitigated
title: 'The timeline spec stated two evidence claims that no read supported: cross-box checks already work, and all 7 decisions are open'
closed: 2026-12-24
created: 2026-11-22
entry_kind: finding
log:
- '2026-12-24 open -> mitigated codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

## F-1 — The timeline spec stated two evidence claims that no read supported: cross-box checks already work, and all 7 decisions are open

**Observed:** 2026-11-22, the builder check (fresh Opus subagent) of `docs/superpowers/specs/2026-11-22-box-timeline-design.md`.

**Claim 1, wrong:** "`LifecycleTree::build` reads every document of the repository … so `cited_target_closed` already follows a citation into another box." The doc comment of `closed_dates` says "every input document"; I read "input" as "repository" and did not check the callers. Verified after: the one production caller of `LifecycleTree::build` is `load_collection_dir_in` (`src/librarian/lifecycle/collection.rs:316`), which passes one folder; `load_docs` and `lifecycle_findings` (`src/librarian/lifecycle/scan.rs:205`, `:252`) are called only from tests. `codescout box <key> check` says in its own scope line "a cited target in another folder is not checked" (`src/cli/boxes/check.rs:78`).

**Claim 2, wrong:** "All 7 have status `open`." I counted decisions with `grep '^entry_kind: decision'` and never read their status. Three `residuals` decisions are `done`.

**Cost if not caught:** the plan would have assumed cross-box resolution is free (the repository-wide set is 3152 tracked `.md` files, not about 100 entries) and that the 7 decisions are in force as they are, when D1 would have hidden three of them.

**Severity:** med — caught before any plan or code; a plan built on it would have needed a rework of D1, D4 and D5.

**Lesson:** a doc comment names the parameter, not the population; read the callers before writing "reads every …". Count a property by reading it, not by the filter that selected the set.

**Status:** open

**Valid:** dated 2026-11-22

**Index row:** | F-1 | 2026-11-22 | med | plan-prose | open | **The timeline spec stated two evidence claims that no read supported** — caught by the Opus builder check |

## Closed

Caught before any plan or code was written: `docs/superpowers/specs/2026-11-22-box-timeline-design.md` D1, D4 and D5 were revised accordingly, and the box `decisions` and `timeline` verbs shipped in `efe7afa07` (2026-11-22).
