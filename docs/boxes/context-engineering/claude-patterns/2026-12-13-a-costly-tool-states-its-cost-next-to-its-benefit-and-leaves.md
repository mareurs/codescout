---
kind: entry
status: open
title: A costly tool states its cost next to its benefit and leaves the call to judgment
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/Agent, PushNotification, CronCreate
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `Agent`: "A fresh agent costs more than it looks … When in doubt, don't spawn." `PushNotification`: "That's the cost. The benefit is they learn something now". `CronCreate`: "Avoid the :00 and :30 minute marks … the user will not notice, and the fleet will."

**Pattern:** a cost model in the description in place of a ban. The model weighs the call; a default ("when in doubt") settles the close cases.

**codescout:** partial. One guide weighs cost against benefit with a threshold: `src/prompts/guides/scribe.md:3` ("about ten entries or twenty box writes … A fork re-reads this conversation, so it costs more than it saves on a small job"). A grep of `src/prompts/**/*.md` for cost wording found no other case, and no codescout tool schema read on 2026-12-13 states a cost.
