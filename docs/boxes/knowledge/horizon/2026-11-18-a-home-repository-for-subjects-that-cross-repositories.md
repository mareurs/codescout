---
kind: entry
status: adopted
title: A home repository for subjects that cross repositories
closed: 2026-12-20
created: 2026-11-18
entry_kind: question
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-12-20 open -> adopted codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-12-20
when: later
---

**Question for the operator:** where does a box live when its subject belongs to no single repository, for example a customer, or a research theme that touches three repositories?

**Rests on:** [[2026-11-18-a-box-can-hold-any-subject-not-only-code]]

**Answers and what each costs:**

- **A git repository of its own, a "home" repository**, with `.codescout/` and no source code. Cost: nobody checked how onboarding and `workspace` behave on a repository without code. A citation from a code repository into the home repository is a citation of another repository, and that form is report-only today, so it gives no edge.
- **One existing repository per subject.** The subject is filed in one repository and cited from the others. Cost: nothing now. The citations from the other repositories are report-only, as above.

**Decided so far (operator, 2026-11-18):** the scope of this ledger is the box and ledger system only. The host is not decided.

**What already holds:** every project must have git (operator decision, 2026-11-18, memory `artifact-identity-state`), so a box with no git repository is not an answer.

## Closed

Operator decision, 2026-12-20: a subject that crosses repositories is filed in one existing repository and cited from the others; no home repository. Both answers cost the same today, since a citation across repositories stays report-only (src/librarian/tools/link_scan/extract.rs:266). Decision filed in the overseer repository: overseer/design 2026-12-20-a-subject-that-crosses-repositories-is-filed-in-one-existing (commit b3f0de23a565). The git-for-every-project constraint now lives in runtime/work-streams 2026-12-13-artifact-identity-redesign, not the memory artifact-identity-state.
