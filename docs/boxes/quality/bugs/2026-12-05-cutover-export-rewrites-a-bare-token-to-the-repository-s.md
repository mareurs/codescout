---
kind: entry
status: fixed
title: cutover export rewrites a bare token to the repository's only ledger that defines it, and path links in agent-read skill files to [[key]], with no check that the text means that ledger or that a [[key]] can be opened
anchors:
- src/librarian/cutover/rewrite.rs sha256:d73de99fe9063de11dabb5186796bfbcad9f234e756298a1009ab25948aae632
closed: 2026-12-06
created: 2026-12-05
entry_kind: bug
log:
- '2026-12-05 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
- '2026-12-06 open -> fixed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: medium
status_since: 2026-12-06
---

**Observed (2026-12-05, O2 migration run, claude-plugins).** The export `claude-plugins:174d8de0` made two kinds of wrong rewrite:

1. **Bare token, wrong scope.** `codescout-companion/skills/migrating-trackers/references/mapping.md:112` said "the fixture's own D-3 row" and `tests/scenarios/migrating-trackers.md` quoted a subagent's answer "Is D-3 a real finding?". Both became `[[active-plan:D-3]]`, because `active-plan` is the only ledger of the repository that defines `D-3`. Both mean the migrating-trackers fixture's D-3 row; the second altered a quotation. The same shape was planned in this repository: the E8 roadmap named MRV-poc's `F-66` and `F-67`, and `cutover plan` of HEAD planned `[[bug-fix-session-log:F-66]]` (fixed by inline code in `788cb0f60`).
2. **Path link in a file that an agent opens by path.** Two `SKILL.md` files had `[references/mapping.md](references/mapping.md)` links rewritten to `[[mapping]]`. An agent loading the skill cannot open `[[mapping]]`, and both skill suites failed (`claude-plugins:8e22c1da` restored the files). The plan then planned the same rewrite again, so `cutover build` refused until `*/skills` was excluded in `.codescout/key-space.toml` (`claude-plugins:1256b74e`). The report listed both files under "Edited files that code reads" but rewrote them anyway.

**Scale.** The 15 exports of the run made about 2,600 bare-token rewrites (backend-kotlin 1,535, ie-pal-engine 638, MRV-poc 124, ha 91, eduplanner-ui 87, lang-pal-engine 61, others under 25). Most target the one ledger that uses the prefix and are likely right; no check tells a right one from a wrong one, and none was audited.

**Sampled audit (2026-12-06, read-only).** The 15 export commits hold 2,645 bare-token rewrites in 12 repositories. Triage by script: 1,485 sit in a document that already named the ledger before the export (its `[[key`, path or file name), 219 in a document that the ledger names back, 1 in the ledger itself, and 940 in neither. A stratified sample of 111 of the 940 (one per repository-and-ledger group, two for groups of 10 or more), read by hand against the ledger entry's heading: four wrong rewrites confirmed in the files (backend-kotlin: a spec's own bold `ADR-2` definition and its citation, a tracker's own list item `Q-3`, a review finding `M-2`, a spec's soft term `T-27`), about ten more wrong by context, the rest right. The wrong ones gather in eduplanner-ui (6 of 7 sampled: archived session logs whose own table rows `W-2`, `W-3`, `W-4` now cite calendar-insight-panel-session-log; a security audit's `H-1` that now cites codescout-usage-frictions; a backend-kotlin tracker's `T-10`) and backend-kotlin (4 to 8 of 30); MRV-poc, ie-pal-engine and the small repositories sampled right except claude-plugins' fixed `D-3`. Three classes: the document's own definition in a table row, bold paragraph or list item (not an entry heading, so the export did not see it); a label of another scheme (review findings, test terms, harness scenarios); a token of another repository. Rough estimate: 10 to 15 % of the 940, so about 90 to 140 wrong citations, mostly in backend-kotlin and eduplanner-ui. A pattern detector (definition-shaped line in the citing file) had low precision, so no automatic repair was made.

**Repair, eduplanner-ui (2026-12-06).** Every one of the 87 rewrites read by hand: 71 wrong, restored to the bare id (`eduplanner-ui:535d5149`, each line byte-equal to its pre-export text), 16 right. The sample had said 6 of 7; the full read says 82 %, so the 10 to 15 % estimate above is too low for a repository whose archived session logs reuse one prefix. **Repair, backend-kotlin (2026-12-06, by that repository's session, checked here).** The 545 suspect rows judged per ledger and file: 198 rows (200 citations, two lines hold two) restored to the bare id in `backend-kotlin:e39f54667` (39 files; every changed line differs from its parent only by citation-to-bare-id), 347 kept. Wrong groups: a tracker's own Q-list (31 rows), T-n and F-n of the gantt-rebalance and cpsat schemes that came to cite the ITS ledgers (about 130), review findings M-n (5), harness scenario ids (12), a chat classifier gap (2), a spec's own ADR-n (3), a design's own ruling labels R-n (4). Not re-audited: the 904 named and 87 backlinked rows; no wrong row was retargeted to another ledger. Measured wrong share of all rewrites: eduplanner-ui 71 of 87, backend-kotlin 198 of 1,537 (36 % of its suspects).

**Expected.** A bare token is rewritten only when the text gives evidence for the ledger (the same document, a ledger the document already cites, or a confirmed rule), or the report lists it for review instead of rewriting it. A file under a harness-dictated skill folder, or one the report marks as read by code, keeps its path links unless the operator opts in.

**The gate keeps moving.** After a repository's export, any new commit that writes a bare token, or that makes a duplicate key unique, makes `cutover build` refuse again. In codescout on 2026-12-06 a peer's harnesses entry (`68e74a441`, the bare `OB-1` token) did it within a day of the export. The live derived index refreshes on its own, so the refusal matters only to a later `cutover build`, but each such commit needs an export and a commit before that build runs.

**Workaround.** Exclude harness-dictated subtrees (`*/skills`) in `.codescout/key-space.toml` before the export; write cross-scope ids as inline code.

## Closed

The cause is gone: the export code is deleted on branch e8-6 (`d61a68179`), so no new wrong rewrite can be made. The wrong citations already committed stay until each repository is read. Repaired: `eduplanner-ui:535d5149`, `backend-kotlin:e39f54667`, `claude-plugins:1256b74e`.

**Audit, MRV-poc and ha (2026-12-06, every rewrite read).** MRV-poc: 151 of 151 right (recon and hygiene ids, the `claude` Iron Laws, the evidence-agent F-n, `SPF-14`, `Q-14`; `MA-83` cites the tracker section that the repository already cites by hand for the same snapshot). ha: 90 of 91 right; the one wrong row, a plan that named `HA-33` as the next free id before the tracker had one, is restored in `ha:2c5d91d`. These two repositories use prefixes that only one ledger defines and no archived log reuses, which is why they read clean where eduplanner-ui did not.

**Not audited:** ie-pal-engine (638, with that repository's session as an optional task), lang-pal-engine (61) and the repositories under 25. Wrong citations there look like valid links, so no build reports them.
