---
kind: entry
status: open
title: 'Follow-ups of the tracker-conventions cut: the claude-plugins handoff and three open decisions'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
status_since: 2026-11-23
topics:
- tracker-conventions-cut
---

The cut is on `experiments` (86c7fc926 .. ce46d35ce): `tracker-conventions` is one 1 KB undeclared topic (citation grammar, `**Valid:**`, `**Rests on:**`, what a box is). Spec `docs/superpowers/specs/2026-11-23-one-tracker-model-design.md`.

claude-plugins handoff, done 2026-11-24 in claude-plugins `d4fae4c`, `6479434`, `92f06d2` and `7da3724` (local, not pushed; D-5 dropped), as designed:
- `codescout-companion/skills/tracker-hygiene/SKILL.md` lines ~16, 234, 264, 321 cite deleted sections or assume guide content. Use `codescout box check` instead of the guide.
- `hooks/il3-deny-hook.test.sh:209` and `hooks/subagent-guidance.mjs:97` name the topic.
- The reconnaissance skill appends frictions and wins to a flat session-log with `append_entry`. A flat file is not a box: file them with `codescout box add` into a stream box.

Open decisions for the operator:
1. Done (010cf1c2d): the reasons behind the four prefix rules are in `docs/conventions/tracker-conventions-derivations.md` § Why the prefix rules exist.
2. Decided 2026-11-23: keep the 1 KB guide; no copy in `codescout box help`. In the last 24 h the guide reached 13 of 41 main sessions and `box help` 17 of 41, with 8 in both. Moving the grammar into the card saves about 200 B per main session, and a copy in both places only adds bytes.
3. Decided 2026-11-24: do not restore the first fact in `librarian.md`; code and tests hold it and the emission budget has no slack. Two facts the E4d work had put in the old guide are held by code and tests only: a green `audit_doc_refs` run proves nothing about an archive move (the finding is `Med` in a tracker, so `--fail-on high` passes), and on a derived-index checkout `<stem>:TOKEN` is lint, not dangling. Restore the first one in `librarian.md` § Archiving / Moving Trackers (about 150 B; the p50 emission budget has almost no slack)?

Related bug: 2026-11-23-the-first-augment-of-a-session-no-longer-ships-the-warning.
