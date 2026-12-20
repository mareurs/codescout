---
kind: entry
status: accepted
title: A negative result names the scope it examined, and stays quiet when it is trustworthy
anchors:
- src/tools/grep.rs#unsatisfiable_absolute_glob sha256:ec1905222770d0d03a757c19211e2384534736fffed65ffa3fd7bc652b088101
- src/tools/grep.rs#WalkAudit/completeness_warning sha256:7d382d31d99a8e798c26232734455b4ba133d9040089e97dc30863b51fff53e2
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-28 accepted confirmed codescout:40319392-8617-4398-a098-928546ea9349'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: migrated from docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md on 2026-11-23
status_since: 2026-12-20
---

**Decision:** A tool that can return a negative result (`0 matches`, `0 memories`, `file not found`, an empty list) must be able to name the scope it examined (the root, filter, directory or index that bounded it) on a suspicious negative, must stay silent on a trustworthy one, and must claim only what is proven, offering the rest as a thing to check.

**Scope:** Every codescout tool, verb or door that searches, resolves or filters and can answer with a negative. Not covered: a confident non-empty value that is wrong (a separate working law, not this decision); the plain zero of `grep` or `symbols` after a clean walk over a populated tree, which stays bare by clause 2.

**Context:** Decided 2026-08-27, distilled from three fixes of that day and from six earlier instances of the same rule that were never named. The three fixes: `grep` gave `0 matches` because a root-relative glob admitted no file once `path` narrowed the walk root; `activate` gave `0 memories` without saying which of two directories it read; `read_file` gave `file not found` without saying which tree it searched, after a subagent changed the default root. Each had been filed as an unrelated bug, one of them misattributed to an LSP staleness window. The earlier instances: `unsatisfiable_absolute_glob` in `grep`, whose doc comment already said "a false negative that looks like a finding is worse than an error", yet the relative-glob case sat unguarded in the same function for nine days; the `accepted` counter of `symbols`' `WalkAudit`, which `grep`'s `WalkAudit` lacked for months; `completeness_warning`; `semantic_starved` in `find`; the read-only hint of `check_tool_access`; and the truncation flag of `read_file`, which shipped rendered nowhere. The rule is descriptive of what the code does when it does it right; the decision gives it a name and adds clause 3.

**Alternatives considered:**
- Leave it as six local idioms. Lost: that was the status quo, and its cost was measured (the nine-day gap inside the function that stated the principle).
- Attach the scope to every negative, always. Lost: a warning on every empty result stops being read, and a correct but irrelevant warning has ended the search for a real cause before.
- A lint or test that every zero carries a scope field. Lost: it enforces clause 1 while it breaks clause 2; no mechanical check can decide which negatives are trustworthy.
- Fold it into `docs/PROGRESSIVE_DISCOVERABILITY.md`. Lost: that document owns output size and overflow hints; this is about the truth of the output. They cross-reference.

**Consequences:** Now easier: the negative-result behaviour of a new tool is a review checklist item, not a future bug; the three mechanisms can be named in review. Now harder: a little more code on every search-shaped tool, and a judgment per tool about which negatives are trustworthy, which clause 2 makes mandatory.

The three mechanisms that satisfy it:
- a pre-flight predicate that returns a `RecoverableError` when the input is unsatisfiable by construction (`unsatisfiable_absolute_glob`);
- a post-hoc audit counter that puts a warning beside the result when the work ran and examined nothing (`WalkAudit` and `completeness_warning`);
- the scope carried on an error that already fails (`read_file`'s `(searched <abs path>)`), the cheapest and most often missed.

Corollary for ties: agreement is not correctness. Two surfaces that disagree can be made to agree or made both right, and on one repository the two look the same; one of the three fixes first chose "agree", which on a second workspace would have made both agree at zero. A disagreement is a signal; removing the signal does not remove the defect.

**Change scenarios absorbed:** A tool gains a filter dimension: the audit counter already answers whether the filter admitted anything. A new false-negative class appears: it lands in one of the three mechanisms instead of a new design.

**Revisit-when:** A measured case where a bare trustworthy zero did mislead a caller, which would put clauses 1 and 2 in conflict. A per-caller identity in the MCP request context, which would make the scope-naming that compensates for the workspace clobber redundant (not the general rule).

**Evidence:** As of 2026-11-23:
- `src/tools/grep.rs:1235-1275` (`unsatisfiable_absolute_glob`): the doc comment with the principle and the 2026-08-18 measurement; called before the walk at `:277`.
- `src/tools/grep.rs:1533-1540` (`WalkAudit`, with `accepted`) and `:1687` (`WalkAudit::completeness_warning`), whose hidden clause fires only when a glob could reach a root dot entry; used on the zero results at `:391,777`.
- `src/tools/symbol/symbols.rs:664-690`: `WalkAudit.accepted` ("Zero here is the strongest signal available that `root` is not the tree the caller meant") and `completeness_warning`, documented "the `None` is the load-bearing half".
- `src/tools/read_file.rs:1113-1122` (`read_file_text`): `file not found: '<path>' (searched <resolved>)`.

## Reaffirmed

2026-12-20: Checked at the bytes. The decision holds. The anchor was the whole of `src/tools/grep.rs`, which 8 commits changed since 2026-11-28 (concept-search hits on a concept-shaped pattern, `max_results` as the cap, the `call_graph` hint removed, moved types); none changes a clause of this decision. The anchors are now the two mechanisms the entry names in that file: `unsatisfiable_absolute_glob` (the pre-flight predicate) and `WalkAudit::completeness_warning` (the post-hoc audit). `completeness_warning` now returns the warning with one `Cause`, which `grep` records for `usage.db` (d23d76254); a clean zero still gets no warning and records no cause. The line numbers under Evidence are older than the code.
