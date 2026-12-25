---
kind: entry
status: dropped
title: 'Proposal: D10''s archive step needs a pre-flight list — five obstacles that one sweep hit'
closed: 2026-12-25
created: 2026-10-30
entry_kind: meta
log:
- '2026-12-25 open -> dropped codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-33 — Proposal: D10's archive step needs a pre-flight list — five obstacles that one sweep hit

**Valid:** dated 2026-10-30

**Observed:** archiving eight session logs on 2026-10-30 met five obstacles that D10's step 5 does not name. Each cost a failed commit, a gate red or a missed citation, and each is cheap to check first.

| Check before the move | Why | Seen on |
|---|---|---|
| Is the file named in `TEMPLATE_EXEMPT` (`src/librarian/tools/append_entry.rs`)? | `check_template` lists `docs/trackers/` and reports every exempt name that no longer exists there. The archive reds a test until the line goes. Delete it from `TEMPLATE_EXEMPT` only; `TEMPLATE_EXEMPT_AT_LANDING` must keep it, because the shrink-only test compares against it. | `pr-review`, `structural-edit-gate`, `worktree-semantic-search` |
| Does a memory cite the path? | `doc(move)` lists `.codescout/memories/*` among `inbound_path_citations`. A dossier grep that excludes `.codescout` misses them. Exclude `.codescout/audit` and keep `.codescout/memories`. | `shell-gating` (`gotchas.md`) |
| Does a same-directory link cite the stem? | A grep for `trackers/<stem>.md` misses `](<stem>.md)` inside `docs/trackers/`. Search for both forms. | `pr-review` (three trackers) |
| Will the commit carry pre-existing dead ids? | The `dead-artifact-ids` hook reads every file in the commit. A touched tracker with an old bug id, archived since it was written, refuses the commit even though the sweep did not cause it. The audit shards in `.codescout/audit/*.jsonl` map an old id to its file name, and `doc(find, filter={or:[{rel_path:{contains:…}}]}, include_archived=true)` gives the new id. | five ids in `deep-agent-workflow-observations.md` and `local-semantic-evaluator-design.md` |
| Does a bare token in a new record resolve? | A bare `F-3` in a new bug file raised the ambiguous count by one until it was qualified as `<stem>:F-3`. | the new `edit_code` bug file |

**Verdict:** a `proposal`. D10 step 5 gains a pre-flight list with these five rows.

**What the dossiers were worth.** Seven read-only agents prepared one dossier each. The sweep spot-checked their claims before writing them into permanent records and found none wrong: the statement-validity W-3 void, `do_replace`'s response shape, the `testing-discipline.md:138` and `seam-classes.md:19` cites, and the `R-152` id all held. The sweep did not re-verify the rest. A dossier is agent-reported until someone checks it, and a digest that quotes one inherits that status.

**A finding is not automatically a fix.** `TEMPLATE_EXEMPT` also names `local-onnx-embedding-session-log.md` and `release-promotion-session-log.md`. Both stay, because those logs stay live.

## Closed

doc(move) now rewrites path citations by itself; the rest is specific to one test file

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/references/d10-distill.md:81
