---
kind: entry
status: done
title: 'Miss: D10 run on a 413-entry log, and steps 1 to 4 give no verdict or method for it'
closed: 2026-12-25
created: 2026-11-24
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-36 — Miss: D10 run on a 413-entry log, and steps 1 to 4 give no verdict or method for it

**Valid:** dated 2026-11-24

**Observed:** the procedure test on `bug-fix-session-log` (1.66 MB, 162 `W-` and 251 `F-` entries, 413 in all). Four read-only agents walked D10 steps 1 and 2 from a 2026-11-24 owner go-ahead, two on the wins and two on the 50 open frictions. Each hit the same classes of gap. (1) Step order: the owner's wrap confirmation is step 3, after the verification it should gate. (2) No verdict for a win with no `Promote-when` (52 of 80 in `W-83..W-162`), for a lesson-only friction (11 of 50), for an obsolete entry, or for an `absorbed` promotion. (3) "Fired" for a count criterion is a recount of the corpus, and the section names no method, extraction script or rule for splitting entries between agents. (4) The status field is free text (38 of 82 in `W-1..W-82`), and `mitigated` and `promoted-to-bug-tracker` are named by no step. (5) The routing is out of date: "CLAUDE.md / skill / memory" and `docs/issues/` where codescout now routes lessons to `docs/conventions/` and box readmes and bugs to the bugs box. (6) A count by heading gives 417 for 413 entries, because four template headings match `## F-` and `## W-`, and a split on `## F-` carries the next `W-` entry along.

**Verdict:** a `miss`. The procedure was written for logs of a few dozen entries, and the first large log exposed it. The size and idle-clock half is `HY-29` and the claude-plugins size bug. The archive step's pre-flight is `HY-33`. This entry is about steps 1 to 4. A measurement on the same run: an archived file stays in `semantic_search` (mode `full` returned archived trackers before the exclusion and none after it; the catalog's `chunk` table, the `doc find` store, holds 2,527 of 54,560 chunks for 101 archived files, by design), so step 4's compaction does not lower the retrieval cost and the archive step needs an `[ignored_paths]` rule in the project's `.codescout/project.toml`, which is untracked and so holds per machine.

**Proposal:** filed as claude-plugins bug `2026-11-24-tracker-hygiene-d10-the-procedure-has-no-verdict-or-method`, with a corrected D10: owner first, one extraction script or box verb that skips template headings, a closed verdict list for wins and frictions, a status vocabulary that matches the entry template, current routing, and a fan-out rule. Nothing is implemented. Until then, a D10 run on a log over about 100 entries should parse it once and hand the agents the table.

**Cost of not fixing it:** each large-log run re-derives the extraction, the verdict list and the routing, and four agents each choose their own. This run spent four agents and about 1.2M tokens on step 1 and 2 classification, part of which was inventing the table format.

## Closed

D10 has the extraction script and closed verdict lists

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/references/d10-distill.md:28
