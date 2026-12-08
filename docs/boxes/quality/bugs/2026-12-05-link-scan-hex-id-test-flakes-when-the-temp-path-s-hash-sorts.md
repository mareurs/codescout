---
kind: entry
status: fixed
title: link_scan hex_id test flakes when the temp path's hash sorts below its fixed id 0123456789abcdef
closed: 2026-12-08
created: 2026-12-05
entry_kind: bug
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
- '2026-12-08 done -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
severity: low
status_since: 2026-12-08
---

**Symptom:** `librarian::tools::link_scan::derived_report_tests::link_scan_reports_every_hex_id_as_a_legacy_form_named_by_its_path` failed once in the DEFAULT lane of `./scripts/gate.sh` on 2026-12-05. The LEAN lane of the same run passed it, and a rerun of the test alone passed.

**Cause (verified):** the report sorts the items of one document by `(line, form, raw)` (`src/librarian/tools/link_scan/derived_report.rs:397`). Line 3 of the fixture holds two hex ids: the fixed `0123456789abcdef` and `id_at(&root, "docs/target.md")`, the hash of a path inside a random `tempfile::TempDir`. The test expects the fixed id first (`derived_report_tests.rs`, the `want` of the test). In the failing run the hash was `00710a1b67b06a4d`, which sorts first, so `legacy_forms.items` came in the other order.

**Rate:** the order flips whenever the hash sorts below `0123456789abcdef`, about 0x0123456789abcdef / 2^64 ≈ 0.44% of runs per lane.

**Fix (2026-12-07):** sorted `want["items"]` in `src/librarian/tools/link_scan/derived_report_tests.rs` by the same `(line, form, raw)` key used by `derived_report.rs`. Verified with `cargo test --lib -- link_scan::derived_report_tests::` and `cargo clippy` (default + `--no-default-features`).

## Closed

Verified 2026-12-08: the fix commit is in HEAD and its regression tests pass (scripts/with-slot.sh cargo test --lib: 67 passed, 0 failed).
