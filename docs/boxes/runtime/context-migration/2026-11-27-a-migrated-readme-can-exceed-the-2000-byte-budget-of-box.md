---
kind: entry
status: blocked
title: A migrated readme can exceed the byte budget of `box check`, and neither `trackers check` nor the skill says so
created: 2026-11-27
entry_kind: friction
log:
- '2026-11-27 open created codescout:dfa4dc75-9d90-4fe6-8335-ab8f20db6a07'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-17 edited:title codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether trackers check or apply reports the readme body size
status_since: 2026-12-17
---

**What happened:** I migrated two trackers with the `migrating-trackers` skill. Both `apply` and `trackers check` finished clean. Later `codescout box <key> check` reported `readme over budget` on both collections: `rag-architecture-lessons-learned` has a readme body of 6051 bytes and `south-pole/questions` has 2005, against a limit of 2000 (`README_BODY_BUDGET` in `src/cli/boxes/check.rs`, line 57). I had already committed both. The two earlier migrations of the day passed because their readmes were small (127 and 538 bytes).

The skill sends the sections that carry text to the readme: "A section whose text matters goes `to = "readme"`" (Step 2), and the worked example does the same. `rag-architecture-lessons-learned` has eight such sections (a thesis, a table of failure modes, a method note, links, history). The readme body I committed was 5585 bytes, before any edit of mine. Nothing in the skill, in `inventory` or in `trackers check` mentions the 2000 byte limit.

**What I did:** For `south-pole/questions` I shortened my own `readme_body` sentence by 26 bytes. For `rag-architecture-lessons-learned` the narrative does not fit. I left the readme over budget, said so in the commit message, and asked the user where the narrative should go.

**Worth keeping:** Run `codescout box <key> check` after `apply`, before the commit. Better: have `trackers check` (or `apply`) add the readme body size to its `review`, and refuse or warn when the sum of the `readme` sections plus `readme_body` goes over 2000 bytes. The skill should also name the limit, and say what to do with a long narrative: move it with `doc` to a report, as it already says for a snapshot.

## Now

The limit is now 3000 bytes with a note at 2700 (`README_BODY_BUDGET` in `src/cli/boxes/readme.rs`). Waits on the operator: whether `trackers check` or `apply` should report the readme body size, and whether the skill should say to run `codescout box <key> check` before the commit. Neither does today: `readme_item` in `tracker_migration/check.rs` checks only that the readme sections are present. Checked 2026-12-17.
