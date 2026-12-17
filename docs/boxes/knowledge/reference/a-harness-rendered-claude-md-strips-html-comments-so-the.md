---
kind: entry
status: in-force
title: A harness-rendered CLAUDE.md strips HTML comments, so the controller read "no markers" and designed a ruling around it
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

## F-18 — A harness-rendered CLAUDE.md strips HTML comments, so the controller read "no markers" and designed a ruling around it

**Valid:** dated 2026-09-28

**Observed:** While preparing Task 7 of the system1 measurement plan, the controller stated that `~/.claude-sdd/CLAUDE.md` carries the operator-rules text WITHOUT its `<!-- BEGIN operator-rules … -->` / `<!-- END operator-rules -->` markers, while `~/.claude/CLAUDE.md` has them. The claim went into the Task 7 dispatch context and into ruling R79's design, which added a text-equality fallback for the markerless case. The source of the claim was the copy of that file shown to the model as session instructions.

**Expected:** The claim reflects the file's bytes.

**Gap:** All three profiles' global `CLAUDE.md` are byte-identical (sha256 prefix `462af94b…`, per the Task 7 review), and all three carry both markers (`grep -c` gives 1 and 1 on each, mtime 2026-09-13). The instruction rendering the harness injects appears to strip HTML comments, so a model reading its own instructions sees the rules' text but not the markers around them. The implementer measured the files and caught this. Its report said so, and the controller verified it with `grep -c` on the paths.

**Cost:** One ruling (R79's markerless branch) was designed for a case that does not exist on this machine. It is kept for robustness, but real data never exercises it. A related mistake in the same hour: the controller's hand-rolled awk summary placed a `###` sub-section under the wrong `##` entry, and a reviewer's independent fence-aware parser corrected it. Neither error shipped, because both were caught by a party that read the bytes.

**Lesson:** The copy of an instruction file shown in context is a RENDERING, not the file. Comments, markers, and anything else the harness strips are invisible there. Before a claim about an instruction file's structure becomes a ruling, a test fixture or a doc, check it against the bytes (`grep -c` on the path, or `sha256sum` across copies). This is the context-injection instance of reconnaissance's "read the actual shape, not docs".

**Index row:** | F-18 | 2026-09-28 | med | context-rendering | mitigated | A harness-rendered CLAUDE.md strips HTML comments, so the controller read "no markers" and designed a ruling around it |

**Promoted from:** [[2026-09-28-a-harness-rendered-claude-md-strips-html-comments-so-the]]
