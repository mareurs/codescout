---
kind: entry
status: done
title: A gate red owned by a live peer's uncommitted markdown — attributed positively, not by adjacency, and gone on re-run
closed: 2026-09-17
created: 2026-09-17
entry_kind: win
status_since: 2026-09-17
archived: 2026-11-30
---

## W-5 — A gate red owned by a live peer's uncommitted markdown — attributed positively, not by adjacency, and gone on re-run

**Valid:** dated 2026-09-17

**Observed:** `./scripts/gate.sh` came back `FMT=0 CLIPPY=0 LEAN=101 DEFAULT=101`.
The single failure was `tests/doc_tool_refs.rs::a_documented_call_names_a_live_tool`,
reporting `src/prompts/guides/librarian.md:199` — *"`link_scan(…)` names no
registered tool."* My diff that session was `src/hardware.rs`,
`src/tools/onboarding.rs`, `src/retrieval/config.rs` and five docs. Nothing I
touched could reach that test.

**What the pattern bought:** two checks, neither of which is "read my own diff":

1. `git show HEAD:src/prompts/guides/librarian.md | grep -c "link_scan(write=true)"`
   → **0**; working tree → **1**. The offending text exists only uncommitted.
2. `python3 bundled/file-provenance.py src/prompts/guides/librarian.md src/hardware.rs`
   → `PEER` / `MINE`, naming sessionId `a3bf229c-…`, name
   `rekey-prefix-entry-id-namespace`, profile `.claude-kat`, **[LIVE]**, with the
   socket to reach it.

**Counterfactual.** The failing line is prose about `link_scan`, sitting in a
guide, one plausible edit away from "fix the stale tool name". Doing that would
have rewritten a live peer's uncommitted markdown mid-edit — the defect
`fmt-mine.sh` exists to prevent, arrived at through a different door. The other
branch is cheaper but still wrong: reading my own 350-line diff for a cause that
was never in it.

**And the red cleared on its own.** A `--no-fail-fast` re-run ~12 minutes later
was **green, zero failures**, and the offending text was gone from the working
tree (the peer's file now staged). So the window was minutes, and CLAUDE.md's
`cli_doc` prescription generalises past `cli_doc`: *re-run before reading your
own diff* — the second run is both the cheapest discriminator and, here, the
whole repair.

**The generalisation worth keeping:** the shared-tree trap CLAUDE.md documents is
stated for a *binary* (`target/debug/codescout` left librarian-less by a lean
lane). This instance had no binary in it. Any test that reads a **working-tree
file** a peer is editing has the same shape — `doc_tool_refs`, `audit_doc_refs`,
`issue_clusters`, `committed_paths` and `claude_md_*` all scan tracked files, so
the population is larger than the binary case and nothing marks it.

**Rests on:** gate run at 2026-09-17T12:2x; re-run at 12:4x, both this session
(`458a8a26`). Attribution re-derived at use, per § *Reaching a Peer Session*.

**Index row:** | W-5 | 2026-09-17 | — | shared-checkout | validated | A peer's in-flight doc edit red the gate; positive attribution (HEAD-vs-worktree + file-provenance) beat reading my own diff, and the red cleared itself |
