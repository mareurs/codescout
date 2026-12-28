---
kind: entry
status: dropped
title: 'A consumer''s residuals readme declares waiting: open, so no status of that collection takes revisit_by'
closed: 2026-12-28
created: 2026-12-18
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-28 edited:title codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
- '2026-12-28 open -> dropped codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
status_since: 2026-12-28
---

Seen 2026-12-17 while fixing the `revisit_by` refusal: the residuals readme of a consumer repository declares `waiting: open`. A status of class `open` takes no date (`StatusClass::needs_revisit` is true only for blocked and deferred), so `block` and `add --revisit_by` are refused for every entry of such a collection. The fix is one line in that readme (`waiting: blocked`), not a change of codescout.

## Closed

It is a line in another repository, and it is filed there. Nothing is left to do in codescout.
