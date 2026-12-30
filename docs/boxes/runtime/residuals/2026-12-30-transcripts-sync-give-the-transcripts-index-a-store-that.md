---
kind: entry
status: open
title: 'transcripts sync: give the transcripts index a store that CODESCOUT_SQLITE_DIR does not move'
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: b8989ba9c
status_since: 2026-12-30
---

With owner records enabled on a shared `CODESCOUT_SQLITE_DIR`, a second `CODESCOUT_TRANSCRIPTS_DIR` sharing that `CODESCOUT_SQLITE_DIR` is refused with project-oriented index ownership advice that does not apply to transcripts, and moving the transcripts store via `CODESCOUT_SQLITE_DIR` weakens the privacy isolation noted on `client_for`.

**Next step:** Keep the transcripts vector index in a dedicated store location unaffected by `CODESCOUT_SQLITE_DIR` in `src/transcripts/search.rs` and its sync writer.
