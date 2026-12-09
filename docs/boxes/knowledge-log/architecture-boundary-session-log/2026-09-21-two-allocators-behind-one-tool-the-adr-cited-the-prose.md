---
kind: entry
status: done
title: Two allocators behind one tool — the ADR cited the prose branch for a params row
closed: 2026-09-21
created: 2026-09-21
entry_kind: friction
status_since: 2026-09-21
archived: 2026-11-30
---

## F-5 — Two allocators behind one tool — the ADR cited the prose branch for a params row

**Valid:** dated 2026-09-21

**Observed:** ADR `docs/adrs/2026-09-21-tracker-state-splits-by-recoverability-not-by-shape.md (deleted; git log --all -- docs/adrs/2026-09-21-tracker-state-splits-by-recoverability-not-by-shape.md finds it)` argued its central cheapness claim — that a derived row's id survives a catalog loss — from `append_entry.rs:294-324`, a three-input allocator whose durable input is a committed frontmatter high-water mark. The range is real and the description of it is accurate. It is also in the **wrong branch**: `:183` opens the prose-ledger path and `:294-324` sits inside it.

A params row takes a different allocator, `augmentation.rs:770-772`:

```rust
let params_next = next_index(&existing_ids, id_prefix);
let next = params_next.max(body_max.map_or(0, |m| m + 1));
```

It never reads `entry_high_water_*`. Measured in a scratch ledger after four `DRV` allocations: `entry_high_water_ADJ: 3`, and **no `DRV` key at all**.

**How it survived reading, which is the portable part.** The tool documentation describes `append_entry` as one behaviour with an optional `entry_collection`, and the sentence that persuaded me — *"computed from the live max across both existing params entries and ids the markdown body already claims"* — is true of **both** allocators. A document that describes two implementations as one cannot tell you which serves your species of call, and nothing in the reading experience marks the gap. Reading harder would not have closed it; only calling both paths did.

**The correction strengthened the design rather than retracting it.** `body_max` reads ids the **committed body** claims, so a derived row's id is durable *iff* `index_row` was written. The parameter the first revision called a convenience is the durability mechanism, and the allocator already warns on the state it guards (`body_max + 1 > params_next` reports params missing rows the body documents).

**Cost if unexamined:** a migration across the 15 params-backed trackers, founded on a durability property their allocator does not have. The failure mode is not loud — after a catalog loss the id is reissued and every citation of it silently re-points at a different row. Caught by the probe (`60b627a2`), not by review, and not by the two readings that preceded it.

**Status:** fixed-verified — ADR amended in `e365a6b3`.
