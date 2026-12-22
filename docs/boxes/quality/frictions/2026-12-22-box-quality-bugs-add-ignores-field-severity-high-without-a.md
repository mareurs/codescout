---
kind: entry
status: fixed-verified
title: box quality/bugs add ignores --field severity=high without a word, then refuses because severity is missing; --severity high works
closed: 2026-12-22
created: 2026-12-22
entry_kind: friction
friction_kind: other
log:
- '2026-12-22 inbox created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
- '2026-12-22 inbox -> fixing codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-22 fixing -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: 0ce94214-127a-4c6c-942a-cb8e0be46caf
severity: low
status_since: 2026-12-22
tool: box
---

No detail given.

## Now

Fixed on `experiments` in `08e82f89b` (`patch-id` `aa3b3b26821aa5347fdf22aa13275358e6f9091f`): `write::parse_field_flag` and `write::field_repair_note` let `add`, `promote`, and `scratch promote` accept `--field <name>=<value>` / `--field=<name>=<value>` as an unadvertised repair for declared fields (with a declared field literally named `field` winning first) and emit `note: read \`--field <name>=<val>\` as \`--<name> <val>\``; `add_args` refuses undeclared/malformed `--field` naming the declared `--<field>` flags instead of silently dropping it. Verified by `cargo test --lib -- cli::boxes::write:: cli::boxes::promote:: cli::boxes::scratch:: an_oversized_file_anchor_does_not_starve_its_neighbours` (431/431 passed, incl. 4 new tests) and `cargo clippy -j 1 --lib --bins --tests -- -D warnings` (exit 0, 0 warnings). Awaiting `./scripts/rb.sh` rebuild and live replay before closing as `fixed-verified`.

## Closed

Fixed in `08e82f89b` (`patch-id` `aa3b3b26821aa5347fdf22aa13275358e6f9091f`), verified by `cargo test --lib -- cli::boxes::write:: cli::boxes::promote:: cli::boxes::scratch:: an_oversized_file_anchor_does_not_starve_its_neighbours` (`431/431` passed, incl. 4 new tests) and `cargo clippy -j 1 --lib --bins --tests -- -D warnings` (exit 0, 0 warnings), and live-replayed on rebuilt `target/release/codescout` (Dec 22 16:56): `--field severity=high` and `--field=severity=med` exited 0 writing `severity` with `note: read \`--field severity=...\` as \`--severity ...\``; `--field bogus=high` exited 2 naming declared `--severity`/`--tool` and wrote no entry; a collection declaring a field literally named `field` accepted `--field alpha` with no repair note.
