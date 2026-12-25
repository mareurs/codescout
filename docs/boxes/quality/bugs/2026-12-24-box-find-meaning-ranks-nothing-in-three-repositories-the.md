---
kind: entry
status: landed
title: 'box find --meaning ranks nothing in three repositories: the vectors sidecar is missing and nothing embeds again'
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
- '2026-12-25 open -> landed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: med
status_since: 2026-12-25
---

**Symptom (2026-12-24):** `codescout box find --meaning "background work notifies on completion"` answers `0 entries ranked` in the main checkouts of codescout and of two other repositories on the same machine. The footer says that 0 of 57649, 0 of 8019 and 0 of 7962 chunks have a vector made by the current embedding model. In codescout, 15 of 15 paraphrased queries found nothing that way.

**Not affected:** `search_by_description` answers from its own index in the same checkout, so the embedder runs.

**Verified:** the sidecar `.codescout/derived.db.vectors` (`src/librarian/derived/vectors.rs`, `VECTORS_REL`) does not exist in any of the three checkouts; `derived.db` does, and is refreshed on each read. The codescout `derived.db` was created on 2026-12-19 at 23:09. Earlier that day the store held almost all vectors: the bug [[2026-12-18-box-find-meaning-leaves-out-an-entry-whose-title-is-the]] quotes 1898 of 57106 chunks without one.

**Not verified:** what removed the sidecars. A file `~/.codescout/usage.db.pre-desktop-restore-20261220-000908` shows a restore of the machine in the same hours, which may be the cause.

**Why it matters:** the page says how to repair it in a footer after an empty answer. The database is rebuilt by itself after a loss, and the vectors are not, so the verb stays empty until someone runs a reindex by hand. It stayed so for five days.

**Fix shape (not decided):** repair the three checkouts with `codescout call librarian '{"action":"reindex","scope":"project"}'`; then either embed in the background when the coverage is 0, or have `--meaning` fall back to the index of `search_by_description`, or refuse with the command instead of an empty page.

**Update 2026-12-25 (repair started, bug still open):**
- A recompile and a restart brought no vectors back: at 12:18 one checkout still had 0 of 8066, and the other two still had no sidecar.
- The binary built at 12:16 holds `d1ecb398c` (a lock for the vectors, a reindex that does not hold `write.lock`, batched embeds). With it, `codescout call librarian '{"action":"reindex","scope":"project"}'` embedded 8095 chunks in 10m18s and 8067 in 9m09s with no error in the two smaller checkouts. `--meaning` ranks entries again in both (checked 13:17).
- The codescout checkout (60619 chunks) was at 31232 at 13:16. Not yet verified there.
- What keeps the bug open: nothing embeds by itself. Chunks added after a reindex have no vector until the next one by hand (25 of 8118 and 6 of 8071 within the hour), so the gap grows again.

## Now

2026-12-25, 16:10 EET. This checkout is repaired: 57805 of 57837 chunks have a vector, and `--meaning` ranks entries. The cause that kept the bug open has a fix in `experiments`, not in the installed build d1ecb398c: 984370108 embeds after `codescout index`, after an auto-reindex and after a box or doc write, and f45885b08 answers by words when no chunk has a vector.

**Verify after the next install:** (1) a new entry gets its vector with no manual reindex; (2) a checkout whose sidecar is missing. The commit message of 984370108 says that the spawn after a write needs a sidecar that exists already, so the case this bug reports may still need one `codescout index`.
