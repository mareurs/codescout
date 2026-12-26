---
kind: entry
status: fixed-verified
title: box edit and box reaffirm leave no write attribution, so the commit guard refuses their files as another session's
closed: 2026-12-26
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-23 inbox -> fixing codescout:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-26 fixing -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 7b72cbf1-39c2-4d0c-844c-d4d81f0705a3
severity: low
status_since: 2026-12-26
tool: box edit
---

## Evidence (auto)

- row 576699 · edit_file · edit_stale_match · 2026-12-13 06:48:50.952 · edit[1]: old_string not found in docs/boxes/context-engineering/context-map/readme.md — hint: Batch aborted — no changes written. Copy the actual bytes shown (or from read_file) and retry. Line numbers count th

## Now

Fixed in commit `ddf54e928` (`patch-id` `152c4cf68e0c4774dad2d7facbc0cb3766fc0623`, landed on `experiments`). Live-verified on 2026-12-26 against the freshly rebuilt installed release binary (`~/.cargo/bin/codescout` -> `target/release/codescout`, built at 14:51 local via `./scripts/rb.sh`):
- In a clean temporary git repository with `.codescout/usage.db`, `codescout box quality/notes add`, `edit`, and `reaffirm` each recorded `input_json.written_paths: ["docs/boxes/quality/notes/2026-12-26-item-one.md"]` on their `call:box` rows, while read-only `box list` omitted `written_paths`.
- `bash tests/hooks-discrimination.sh` passed `541/541` (`failed=0`), including all `15/15` `call:box written_paths` discrimination assertions (own write clears peer's older write, peer write refuses guard, exit-1 partial write still attributes, refused error without `written_paths` does not attribute, cross-project isolation).
