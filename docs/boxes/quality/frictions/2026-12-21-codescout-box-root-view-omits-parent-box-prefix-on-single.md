---
kind: entry
status: fixed-verified
title: codescout box root view omits parent box prefix on single-collection ledgers, misleading agents into calling box <collection>
closed: 2026-12-22
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:anonymous'
- '2026-12-22 inbox -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: low
status_since: 2026-12-22
tool: box
---

When a box holds a single ledger collection (e.g. docs/boxes/team/bugs/readme.md), the root view `codescout box` prints `bugs (ledger)` instead of `team/bugs (ledger)`. Agents then invoke `codescout box bugs ...` or pick an ambiguous short name, triggering `no collection _ has a readme` refusals. Printing the full `<box>/<collection>` address (or showing the parent box key) would prevent the refusal on first call.

## Closed

Fixed in `92052cbe4` (`patch-id` `cb92a315911a28e23f8876664b46a1c28adeb789`): `box_line` in `src/cli/boxes/open.rs` now prints `<box>/<collection>` when a single-collection box key differs from its collection path (keeping matching single-name boxes like `alpha/alpha` shown as `alpha`), and `names::collection_targets` uses the full address whenever a box key (with a readme or any collection below it) shadows a leaf name, matching `names::aim`. Verified by `cargo test --lib -- cli::boxes::names:: cli::boxes::open:: cli::boxes::new::tests::a_file_name_with_control_characters_is_shown_on_one_line_in_the_list cli::boxes::tests::` (232/232 passed, 0 failed, incl. `single_collection_box_with_different_name_shows_box_prefix_in_root_view` and `a_collection_target_uses_full_address_when_another_box_holds_its_leaf_name`), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings), and live replay on rebuilt `target/release/codescout` (Dec 22 08:38): root view printed `team/bugs (ledger)` and `alpha (stream)` (no bare `bugs (ledger)`), and `--json` emitted `("team/bugs", "team/bugs")` when box `bugs` shadowed the leaf.
