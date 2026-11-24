---
kind: entry
status: open
title: Every memory, entry and stored record carries dates, so a reader can judge staleness; and what other metadata to show
created: 2026-11-24
entry_kind: idea
log:
- '2026-11-24 open created codescout:0129f6f1-98b8-4cfa-8db5-5151906e966a'
- '2026-11-24 edited:source codescout:0129f6f1-98b8-4cfa-8db5-5151906e966a'
- '2026-11-24 edited:when codescout:0129f6f1-98b8-4cfa-8db5-5151906e966a'
source: operator request 2026-11-24, session 0129f6f1
status_since: 2026-11-24
when: now
---

**Priority: max.** The operator asked to file this as high, max priority: an enhancement that must not be forgotten.

## Why

A reader of a memory, an entry or another stored record cannot tell how old it is, so cannot tell whether it is stale. Agents then act on old facts as if they were current. Several records already say "verified 2026-09-08" in prose, which shows the need, but no machine can read it.

## What exists today

Verified 2026-11-24 at `experiments` `59576f279`:

- A box entry has `created`, `status_since` and a dated `log` in its frontmatter (for example `docs/trackers/ledgers/horizon/2026-11-22-a-local-box-the-box-structure-outside-git-with-a-local-git.md`). The hot view prints "open since <date>".
- A codescout memory under `.codescout/memories/` is a plain markdown file with no frontmatter. Its only date is the file modification time, which a checkout, a merge or a copy resets.
- A memory's `.anchors.toml` sidecar holds only `path` and `hash` pairs, with no date.
- `memory(action="read")` and `memory(action="list")` were not checked for a date field in this session.

## What is missing

- A date on every memory: created, last edited and last verified. Last verified is the useful one for staleness, and nothing records it.
- One shared meaning of the dates across entries, memories and other stored records, so a reader asks one question: how old is this, and when did someone last confirm it?
- A decision on how a tool shows the age. Showing it costs bytes in every read (IRON LAW 4, token economy). Showing it too little hides the risk.

## Questions to settle (design, not yet decided)

- **Which dates?** `created`, `updated`, `verified`, and a `verified_at_commit` so a reader can compare it with `HEAD`. Which of them are worth their bytes?
- **Where do they live?** Frontmatter in the memory file, the anchors sidecar, or the catalog index. A file mtime is not enough because git does not keep it.
- **How are they shown?** A relative age ("34 days") reads faster than a date. A flag only past a threshold ("stale: 90 days, anchors changed") costs fewer tokens than an age on every line. The hot view already has "revisit and stale flags" and may be the model.
- **What other metadata?** Candidates: source (who or what wrote it), `verified_by` (a session or a command), confidence, scope (project, repository, umbrella), a `supersedes` link, and the anchors that already exist. The set must stay small.
- **Who maintains `verified`?** A read must not change it. An explicit verify action, or a successful anchor check, may set it.

## Cost against the IRON LAW

- Simplicity: it adds fields to every record. Keep one model for entries and memories, so the cost is one model, not two.
- Token economy: age on every read costs bytes. A flag past a threshold is cheaper.
- Few turns: the age must arrive in the call that returns the record, not in a follow-up.

## Resume

Run the design with `buddy:architecture-snow-lion` and `superpowers:brainstorming`. Start by checking what `memory(action="read")` returns today and how the hot view computes its stale flag, then pick the smallest set of dates.
