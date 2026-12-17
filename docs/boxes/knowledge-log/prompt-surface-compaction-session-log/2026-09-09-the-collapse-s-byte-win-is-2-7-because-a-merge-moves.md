---
kind: entry
status: dropped
title: the collapse's byte win is 2.7%, because a merge moves parameters rather than deleting them
closed: 2026-12-17
created: 2026-09-09
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-11 — the collapse's byte win is 2.7%, because a merge moves parameters rather than deleting them

**Observed:** This log's headline `tools/list` figure was **27 tools / 58,882 chars**, measured
before the 2026-09-02 collapse and annotated in-place as over-counted. Its replacement — a
~28.7k-token re-measurement — went into `resume-tool-surface-structural-mechanisms` at `284c82bd`,
which is now `status: archived`. So the live tracker carried a number known to be wrong, and the
correction sat in a closed record: two documents, neither of which a reader gets right alone.

**Re-derived 2026-09-09, not cited.** Both instruments, run in the same session, agree exactly:

| | desc | schema | annot | TOTAL | tools |
|---|---|---|---|---|---|
| `scripts/probe_tool_surface.py` | 7060 | 49479 | 757 | **57296** | 21 |
| `cargo test --lib tool_surface_report_lengths` | 7060 | 49479 | 757 | **57296** | 21 |

The agreement is the point, not a formality: the probe's own trap 1/2 says a mismatch between it
and `list_tools` makes any delta meaningless. Two independent readers of the same surface, so this
is corroboration rather than one instrument quoted twice.

**The finding, and it inverts the expectation the collapse was argued on.** Six tools removed
bought **1,586 chars — 2.7%**. A collapse is a **merge, not a deletion**: the folded tools'
parameters moved into the survivors rather than leaving. The same run shows where they went —
`doc` alone is **18,556 chars over 62 params**, and `librarian` **10,276 over 41**, together 50% of
the whole surface across two tools. **So a tool COUNT is a bad proxy for surface cost**, and this
log had been reasoning in tool counts. The probe already reports the cut that does track cost —
`prose 37,625 (65.7%) / machine 19,671 (34.3%)` — and its trap 4 warns that prose cuts must not aim
at `desc`, which is tool descriptions only; parameter descriptions live inside `schema`.

**And the budget now has zero slack:** the same test prints `budget 57296, headroom 0`. The ceiling
was set to the post-collapse total, so the next parameter added to any tool reds the gate. That is
a design choice worth knowing before someone reads the red as a regression rather than as the
budget doing its job.

**Build provenance, added 2026-09-10.** These four numbers were taken with
`scripts/probe_tool_surface.py`, whose `--binary` defaults to `target/debug/codescout`, and with
`cargo test --lib`, which runs default features. The live binary is neither: `cargo rb` is
`--release --features server-stack,local-embed`. Re-probed against BOTH at the same instant, the
advertised surface is identical on all six dimensions, so `57296` describes the served binary too.
See the paired `W` entry for the controls. Without it this figure would be a default-lane number
quoted about a server-stack binary, which `CLAUDE.md` § *Development Commands* warns against by name.

**What this does not establish.** Nothing here says the collapse was not worth doing — the argument
for it was Iron Law legibility and one call shape per concern, not bytes, and 2.7% is only a
refutation of the *byte* case if someone made one. It also says nothing about resident prompt cost:
`A-38` records that Claude Code injects tool **names** and defers ~85% of schema to `ToolSearch`,
so wire chars and per-turn chars are different quantities and this is the wire one.

**Valid:** dated 2026-09-09

**Rests on:** `scripts/probe_tool_surface.py` and `src/server.rs`'s `tool_surface_report_lengths`,
both run 2026-09-09; `docs/trackers/prompt-hamsa-audit-log.md:A-38` for the deferral calibration;
`docs/plans/2026-09-09-tool-collapse-post-merge-queue.md` § *OWED* item 6, which owed this entry.

**Index row:** | F-11 | 2026-09-09 | med | prompt-surface | open | The collapse's byte win is 2.7% — a merge moves parameters into the survivors rather than deleting them, so a tool COUNT is a bad proxy for surface cost; and `budget 57296, headroom 0` leaves no slack |

## Closed

Swept 2026-12-17 (D16). Obsolete: the surface is now 14 tools and TOOL_SURFACE_CHAR_BUDGET is 21_000 (src/server.rs:6680). The measured figures no longer describe anything. The current work is A-57 in the prompt-hamsa box.
