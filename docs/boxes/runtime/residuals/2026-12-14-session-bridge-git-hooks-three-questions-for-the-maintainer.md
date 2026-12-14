---
kind: entry
status: open
title: 'session-bridge git hooks: three questions for the maintainer were never answered'
created: 2026-12-14
direction: box
entry_kind: residual
log:
- '2026-12-14 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
source: knowledge/reference session-bridge-git-hooks-remaining-in-order-1-of-2 (item 4)
status_since: 2026-12-14
---

The session-bridge git hooks work of 2026-11-17 is finished (the trailer adoption landed as `c998815fb`, the claude-plugins side is merged, the operator kept codescout's own pre-push guard). Three questions for the maintainer of `claude-plugins` stayed open in its note; whether they were decided elsewhere was not checked on 2026-12-14:

1. Should the trailer hook install itself with the plugin?
2. Should `post_notice` fail loudly when the socket is missing? The README is silent about it.
3. Should a test tie the skill to the README?

The notes of that work are archived in `knowledge/reference` (keys start with `session-bridge-git-hooks-`; read with `show <key> --full --all`).

**Done when:** each question is answered in `claude-plugins`, or dropped.
