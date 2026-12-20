---
kind: entry
status: fixed-verified
title: 'box promote: the promoted entry gets a shortened title with ''(from <box>/<collection>)'' and a key with a ''-from-<box>-<collection>'' suffix, because the source key exists in the source collection; it needs an extra ''edit --title'' and the key stays odd'
closed: 2026-12-20
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-20 fixing -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 6f8626b7-5c3e-4981-9fcd-4638299fcc7f
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on `experiments` in commits `df3f94403`, `59477d87e`, `d87cada1b`, and `de5f8d61f` (test & clippy fixes in `fc0434366`, `3edcb9ad3`): `promote` preserves the full source title and retries with a clean `-2` (`-3`, ...) `extra.fixed_stem` suffix on same-day key collision. ADR `2026-11-23-a-box-verb-does-what-the-agent-meant` amended. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

## Closed

Replayed 2026-12-21 on the installed release binary built 2026-12-20 22:26 (fix df3f94403, 59477d87e, de5f8d61f): promoting a `notes/log` entry into `quality/bugs`, whose key already exists in the source collection, kept the full title and filed under the key `...-title-2`, with the note `the key ... already exists; filed under key ... with the full title`. Residual (not the asked scenario): two entries whose long titles share the same first 60 characters, promoted into one collection, refuse with `path exists ... give another title`: the `-2` retry in `src/cli/boxes/promote.rs:1017` matches only the `give a title` refusal of a clash with another collection's key, not the `path exists` refusal of a file already in the target collection; the refusal names its remedy.
