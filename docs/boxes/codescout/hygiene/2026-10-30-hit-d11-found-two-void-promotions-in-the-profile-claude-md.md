---
kind: entry
status: done
title: 'Hit: D11 found two void promotions in the profile CLAUDE.md files and eleven pointers to a skill body that was split'
closed: 2026-12-25
created: 2026-10-30
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-31 — Hit: D11 found two void promotions in the profile CLAUDE.md files and eleven pointers to a skill body that was split

**Valid:** dated 2026-10-30

**Observed:** the 2026-10-30 sweep ran D11 for the first time since 2026-08-20 and found two kinds of promotion drift.

**1. Two promotions are void at their named target.** `prompt-surface-compaction-session-log:W-4` names the section "Measurement — Never State a Count Your Instrument Did Not Measure" in three profile `CLAUDE.md` files. `statement-validity-session-log:W-3` names the section "Subagent Dispatch — Model Floor + Review Escalation" in the same three. Checked on 2026-10-30 with a grep over all four profile files (`~/.claude`, `~/.claude-sdd`, `~/.claude-kat`, `~/.claude-stef`): the compaction W-4 heading and phrases, and `mutation`, the W-3 back-citation and "Model Floor", each return 0 matches. The four files now hold a generated operator-rules block and a section titled "Subagent Dispatch — Review Escalation". The cause was not established: no record names it. The `docs/trackers/operator-rules.md` tracker has no rule on counts or instruments. The fourth profile (`~/.claude-stef`) never appeared in either pointer, which is D11 rule 1 again.

**2. Eleven pointers name a file that was split.** Ten R-entries and one bug-fix win pointed at `reconnaissance/SKILL.md` § Phase 1. The case law moved to `references/seam-classes.md`. Each id is back-cited there in the served `1.20.25` copy of all four profiles, so the claims hold and only the location was stale. The owner approved the repoint, and the sweep wrote it for ten of them. The bug-fix `W-91` pointer is still open, because `docs/trackers/bug-fix-session-log.md` carries a peer's uncommitted edits.

**Verdict:** a `hit`, with two lessons.

- **The target class "a skill's body" is not stable.** A skill that splits its body into references keeps the claim and loses the address. D11's rule 3 (prefer a back-citation to a quote) found the claim fast: a `grep` for the id over the whole skill directory settles it in one step. **Proposal:** make D11 search the target's directory for the back-citation id, not only the named file, and report "moved within the target" as `repoint`.
- **A generated block can erase hand-written promotions.** The operator-rules compiler owns part of each profile file. A promotion into a hand-written section of the same file survives only until the file is regenerated. **Proposal:** a promotion into a user-global file should name the generator's input (`docs/trackers/operator-rules.md`), not the output.

**Deferred verdicts:** for compaction W-4 the sweep offered "retire the promotion" and "re-land as an operator rule", and the owner chose to defer on 2026-10-30. A dossier agent found the statement-validity W-3 void, and the sweep re-verified it by grep. The owner has not been asked for a verdict on W-3, so it has none. Neither promotion was changed.

**A finding is not automatically a fix.** `OP-1` states a general verify rule, but it does not state the narrower publication-step rule that W-4 promoted. Calling W-4 `absorbed` would be a stretch.

## Closed

both promotions got a verdict: W-3 repointed, W-4 promoted by ruling

Evidence: docs/trackers/archive/statement-validity-session-log.md:40
