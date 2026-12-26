---
kind: entry
status: fixed
title: 'no_librarian_production_read_bypasses_the_read_door is red on experiments: context_derived_tests.rs reads a sidecar with std::fs'
closed: 2026-12-26
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-26 open -> investigating codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 investigating -> landed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 landed -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: med
status_since: 2026-12-26
---

Seen 2026-12-26 at 691e3e639 (still so at 9469af5f4), `scripts/with-slot.sh cargo test --lib`: 14,106 passed, 1 failed.

```
src/librarian/read_door.rs:1450:9: tools/context_derived_tests.rs: `&& std::fs::read_to_string(&sidecar)` reads a file outside the read door; route it through `read_door` (or, for a file no repository names, add it to ALLOWED with a reason)
```

The read is at src/librarian/tools/context_derived_tests.rs:1914, last changed by d3a0bbc84. The file is a test module of its own name (`*_tests.rs`), so either the scan should leave such files out, or the read gets an ALLOWED line with its reason. The release gate is red until then.

## Fix provenance

- **SHA:** `b840f716c6add912cd2f9c1a5eb344bda3b63cc6` (`feat/onboard-workspace-box`)
- **patch-id:** `8fd49badde291ad8d5e57606d24f8ce96488b77a`

## Closed

The scan now leaves out a test file declared with `#[cfg(test)]` and `#[path]`; the pattern matches two declarations, context_derived_tests.rs and get_derived_tests.rs, both test files. No ALLOWED line was added.
