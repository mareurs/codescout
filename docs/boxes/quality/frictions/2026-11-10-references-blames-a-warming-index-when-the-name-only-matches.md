---
kind: entry
status: fixed-verified
title: '`references` blames a warming index when the name only matches same-named locals'
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-1
friction_kind: misleading-output
log:
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: med
status_since: 2026-11-28
tool: references
---

## FR-1 — `references` blames a warming index when the name only matches same-named locals

**Valid:** dated 2026-11-10

**Kind:** misleading-output · **Tool:** `references` · **Severity:** med

**Status:** open

**Fix:** committed in `5d0ee2421` (patch-id `655d6d953b36bfcec6582a981e21b51229116bdb`), 2026-11-11. The zero-with-scan-hits warning now names what was proven, not a cause. Checked live on a rebuilt server (2026-11-12, binary built 13:49 EET), in a scratch Rust crate with rust-analyzer: `unused_helper` defined in `src/lib.rs` and a local of the same name in `src/other.rs` returned `LSP returned 0 references outside the definition file, but \`unused_helper\` appears as a whole word in 1+ other source file(s) (e.g. src/other.rs) — the text scan cannot tell a call site from a same-named local, field or comment, so either the reference index is not complete yet or those hits are not uses.` One call, one language. Not shown: that agents act differently on the new text. Status stays open until `usage.db` shows the effect.

**Confidence:** code path verified, outcomes sampled

18 of 248 successful `references` calls (2026-10-12 to 2026-11-10 UTC) return this warning: "LSP returned 0 references outside the definition file, but `<sym>` appears as a whole word in N+ other source file(s) … the reference index may still be warming after a reindex." The text is built at `src/tools/symbol/references.rs:493`. In 12 of 12 symbols checked, the other-file hits were same-named locals, doc comments, tests or fields. So the LSP answer was right and the stated cause was false. ADR 2026-08-27 clause 3 says: claim only what is proven.

**Detail:** [references-zero-warning-blames-a-warming-index.md](../../../trackers/frictions/references-zero-warning-blames-a-warming-index.md)

**Index row:** | FR-1 | 2026-11-11 | med | misleading-output | references | open | **`references` blames a warming index when the name only matches same-named locals** — warning text at references.rs:493 |

## Closed

5d0ee2421 (an ancestor of HEAD) rewrote the zero-with-scan-hits warning at src/tools/symbol/references.rs:497 so it names both explanations and no longer asserts a warming index. Test the_zero_with_scan_hits_warning_does_not_assert_a_warming_index pins it.
