---
kind: entry
status: open
title: timeline --entry drops the supersession chain silently for a decision whose key is also a plan file's stem
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-22
---

**Open.** `codescout box <box> timeline --entry <key>` calls `chain(set, key)` (`src/librarian/lifecycle/timeline/mod.rs`), which resolves the key with `set.doc_of(key)`. When the decision's key is also the stem of a plan or spec file, the index answers Many, `start` is None and the chain is just `[key]`: predecessors and successors vanish with no refusal and no file named. This is the class of defect that `assess` had (fixed in the final fix wave of the timeline work); `chain` was out of that wave's scope.

What would close it: hand `chain` the held `&Doc` as `assess` takes it, or refuse an ambiguous key naming the colliding files, as `resolve_olds` does. Add a test with a decision and a plan file that share a stem and a two-step chain.

Source files: `src/cli/boxes/timeline.rs` (`resolve_entry`, about line 811), `src/librarian/lifecycle/timeline/mod.rs` (`chain`).
