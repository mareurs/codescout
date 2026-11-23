---
kind: entry
status: open
title: 'bundled/ move: the packaged-includes gate has six test-rigor gaps and one boundary the operator has not ruled on'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
status_since: 2026-11-23
topics:
- bundled-folder
---

Open after the move of the 18 embedded files to `bundled/` (merged as `58df8c279`; design `docs/superpowers/specs/2026-11-23-bundled-folder-design.md`). None lets a real packaging defect through today; each is a place where `tests/packaged_includes.rs` or its neighbours can go green over one.

1. `tests/packaged_includes.rs` (`every_bundled_file_is_embedded_and_every_escaping_script_embed_is_bundled`): no guard that `tracked("bundled/")` is non-empty. A typo in the literal argument makes direction 1 pass over nothing. Close with `assert!(bundled.contains("bundled/write_targets.py"))`.
2. `membership_violations`: the `shipped_exceptions` parameter has no effect under the `.py`/`.sh` narrowing (all three `!docs/` exceptions are `.md`), and the live test goes red if `Cargo.toml` ever loses its last `!docs/` entry. Drop the parameter and say why in the doc comment, or add a unit row with a `.py` exception.
3. The `.sh` arm of the narrowing has no test. Add `scripts/c.sh` to the first unit test's set and make the count 3.
4. Boundary, needs a ruling: a runtime `.js`, `.mjs`, `.bash` or `.PY` embedded from `scripts/` is caught only by the survival gate, whose remedy text says "add a `!path` exception". That is the approach the operator rejected for scripts. Decide: extension list or "not a known non-script asset".
5. `include_str_literals`: an unclosed `include_str!(` records the whole rest of the file as the `Unreadable` raw text (token cost when it reds), and the `OUT_DIR` exemption still applies to that variant. Truncate the raw text to its first line and skip the exemption for it.
6. The unclosed-paren test does not pin that calls before the unclosed one are kept (add a fixture with a valid `include_str!("a")` first).
7. `embedded_targets` covers only the root package; `crates/` has no escaping embed today (grep), so nothing is lost until one is added.

Close when items 1 to 3, 5 and 6 are fixed and 4 is ruled.
