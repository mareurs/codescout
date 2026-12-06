---
kind: entry
status: open
title: cutover export rewrites a bare token to the repository's only ledger that defines it, and path links in agent-read skill files to [[key]], with no check that the text means that ledger or that a [[key]] can be opened
created: 2026-12-05
entry_kind: bug
log:
- '2026-12-05 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
severity: medium
status_since: 2026-12-05
anchors:
- src/librarian/cutover/rewrite.rs sha256:d73de99fe9063de11dabb5186796bfbcad9f234e756298a1009ab25948aae632
---

**Observed (2026-12-05, O2 migration run, claude-plugins).** The export `claude-plugins:174d8de0` made two kinds of wrong rewrite:

1. **Bare token, wrong scope.** `codescout-companion/skills/migrating-trackers/references/mapping.md:112` said "the fixture's own D-3 row" and `tests/scenarios/migrating-trackers.md` quoted a subagent's answer "Is D-3 a real finding?". Both became `[[active-plan:D-3]]`, because `active-plan` is the only ledger of the repository that defines `D-3`. Both mean the migrating-trackers fixture's D-3 row; the second altered a quotation. The same shape was planned in this repository: the E8 roadmap named MRV-poc's `F-66` and `F-67`, and `cutover plan` of HEAD planned `[[bug-fix-session-log:F-66]]` (fixed by inline code in `788cb0f60`).
2. **Path link in a file that an agent opens by path.** Two `SKILL.md` files had `[references/mapping.md](references/mapping.md)` links rewritten to `[[mapping]]`. An agent loading the skill cannot open `[[mapping]]`, and both skill suites failed (`claude-plugins:8e22c1da` restored the files). The plan then planned the same rewrite again, so `cutover build` refused until `*/skills` was excluded in `.codescout/key-space.toml` (`claude-plugins:1256b74e`). The report listed both files under "Edited files that code reads" but rewrote them anyway.

**Scale.** The 15 exports of the run made about 2,600 bare-token rewrites (backend-kotlin 1,535, ie-pal-engine 638, MRV-poc 124, ha 91, eduplanner-ui 87, lang-pal-engine 61, others under 25). Most target the one ledger that uses the prefix and are likely right; no check tells a right one from a wrong one, and none was audited.

**Expected.** A bare token is rewritten only when the text gives evidence for the ledger (the same document, a ledger the document already cites, or a confirmed rule), or the report lists it for review instead of rewriting it. A file under a harness-dictated skill folder, or one the report marks as read by code, keeps its path links unless the operator opts in.

**The gate keeps moving.** After a repository's export, any new commit that writes a bare token, or that makes a duplicate key unique, makes `cutover build` refuse again. In codescout on 2026-12-06 a peer's harnesses entry (`68e74a441`, the bare `OB-1` token) did it within a day of the export. The live derived index refreshes on its own, so the refusal matters only to a later `cutover build`, but each such commit needs an export and a commit before that build runs.

**Workaround.** Exclude harness-dictated subtrees (`*/skills`) in `.codescout/key-space.toml` before the export; write cross-scope ids as inline code.
