---
kind: entry
status: inbox
title: 'box migrate: relative links are listed by hand although the old and the new path are both known'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box migrate
---

Of 20 by-hand items on claude-plugins, 19 were relative links such as ../../trackers/ledgers/bugs/<entry>.md, whose target migrate has just moved to docs/boxes/bugs/bugs/<entry>.md. Four files held five links and one dead artifact id; the fix was a sed per line (claude-plugins:bd55233). The rewrite is mechanical when the target is a moved file, and the link text is not changed.
