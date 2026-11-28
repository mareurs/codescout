---
kind: entry
status: done-archived
title: 'BL-67: `export_augmentations` will not rewrite a sidecar whose shape changed'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-67
**Task:** `export_augmentations` will not rewrite a sidecar whose shape changed, so a `params_schema` edit silently does not travel
**Status:** done-archived
**Status note:** **done, archived** — `5f88be65`, patch-id `59ba22f9d7a6dfed66fcd8e551e09455b5c58f32`. A peer commit that does not name this entry, closed by a **verify-open pass** rather than a gate. **The title now describes intended behaviour:** `export_augmentations` still reports `exported: 0` for a stale-but-existing sidecar, correctly — export CREATES, never refreshes. The fix is one layer up: `artifact_augment` writes a shape change through to an existing sidecar at both shape-writing sites, byte-guarded so a params-only merge leaves the file untouched by construction, and sidecar-ahead ([[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]]'s restore path) stays untouched. Re-reproduced end-to-end on a throwaway artifact: prompt and enum both travelled with no export step, after which export reported `0` — the original symptom's number, now meaning the opposite, which is why the naive check reads as *not fixed*
**Bug:** [[2026-08-30-export-augmentations-will-not-rewrite-a-sidecar-whose-shape-changed]]
**Phase:** 2

### BL-67 — `export_augmentations` will not rewrite a sidecar whose shape changed

**Status:** done-archived — fixed 2026-08-30 by `5f88be65`, patch-id `59ba22f9d7a6dfed66fcd8e551e09455b5c58f32`; bug file archived.
**Valid:** dated 2026-08-30
**Rests on:** `docs/issues/archive/2026-08-30-export-augmentations-will-not-rewrite-a-sidecar-whose-shape-changed.md` (`689fb62e40557480`); `BL-50` item (2), where this was first recorded as a known consequence.

[[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]] recorded this as non-blocking on the reasoning that "the export is idempotent".
Idempotent is exactly the problem: the export satisfies a sidecar's **existence**, and
re-running it on a changed shape is a no-op that reports success.

Found while widening this queue's own `status` enum from 7 values to 10 (`2a8decc5`). The
catalog took the change immediately — `artifact(get)` and `doctor` both saw the new enum,
and `params_status_drift` went 6 → 1 on the strength of it. `fix=export_augmentations`
then reported `exported: 0`, and the committed YAML still carried the seven-value list at
line 68 along with a prose prompt restating the old vocabulary. Had that shipped, the next
machine's `reindex` would have re-attached the stale shape and silently invalidated every
row written under the new one.

The reason it is split from [[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]] rather than folded into it: [[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]]'s remaining item is
**structurally unclosable from this machine** (a shape whose only copy is another
machine's gitignored catalog), while this is a write-path defect with a cheap local
reproduction. Two items with the same origin and unrelated remedies do not belong on one
row.

**The fix is a design question, not a one-liner, and the obvious answer is probably
wrong.** Unconditional re-export would clobber a sidecar that is legitimately ahead of the
catalog — which is precisely [[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]]'s restore path, where the committed shape is the only
surviving copy. Catalog-ahead means an edit did not travel; sidecar-ahead means another
machine's shape has not been adopted yet. Only the first is a defect, so the primitive is
probably a `doctor` check reporting divergence in both directions with the write behind an
explicit fix.

**Next:** run the reproduction — it distinguishes an existence check from a broken
content comparison from a deliberate no-clobber guard, and those need different fixes.
