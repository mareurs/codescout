---
kind: entry
status: done
title: CAP-7 says check 3 needs no design — but `doctor` cannot reach the `[[project]]` list at all
closed: 2026-08-19
created: 2026-08-19
entry_kind: friction
status_since: 2026-08-19
archived: 2026-12-01
---

## F-6 — CAP-7 says check 3 needs no design — but `doctor` cannot reach the `[[project]]` list at all

**Observed:** 2026-08-19, post-compaction scout before implementing [[capability-proposals:CAP-7]] check 3
(`declared_root_missing`) in `docs/trackers/capability-proposals.md`.

**When:** Phase 1 reconnaissance, before writing any code — triggered by that tracker's own
augmentation prompt, which says the `Substrate check` line is the load-bearing part and must
be re-verified before acting.

**Expected ([[capability-proposals:CAP-7]] substrate check):** *"**Check 3 is fully specified already**, by the bug it
would have caught … names the assertion, the report shape, and says to site it next to
`abs_path_outside_managed_roots`. Nothing needs designing."* And separately: *"**Genuinely
missing:** no check reads bug-file frontmatter at all, and nothing resolves a git SHA"* —
naming git as the only new dependency, for check 1.

**Got (scouted reality):** the *assertion* is specified. The *substrate* is not, in two ways
neither [[capability-proposals:CAP-7]] nor the bug file mentions:

1. **`doctor` has no handle to the project list.** Its `ctx.workspace` is
   `crate::librarian::workspace::WorkspaceConfig` (`src/librarian/workspace.rs:9`), which
   carries `.roots` and umbrellas. The `[[project]]` entries live on a **different type with
   the same name** — `crate::config::workspace::WorkspaceConfig`
   (`src/config/workspace.rs:4-12`), whose `projects: Vec<ProjectEntry>` holds the
   `{id, root}` pairs (`src/config/workspace.rs:39-46`). Nothing threads the latter into
   `ToolContext` (`src/librarian/tools/mod.rs:84-103`). The check must therefore locate,
   read and parse `.codescout/workspace.toml` itself — precedent at
   `src/tools/config/mod.rs:511-515` — or the plumbing must change. A same-named type on
   the context field is exactly the shape that reads as "already available".

2. **The worktree case is a live decision, not an edge case.** The config is gitignored, so
   it does not travel into a linked worktree; when it is absent there, discovery silently
   falls back to the **main** checkout's settings, a state the code already names
   `topology: "inherited"` (`src/tools/config/mod.rs:939-948`). So "the active workspace
   config" is ambiguous in precisely the situation this repo is usually in — five linked
   worktrees exist right now. Which root the declared `root` resolves against, and whether
   an inherited config should be checked at all, has to be decided before the check can
   report anything trustworthy.

**Probable cause:** the substrate check was written from the *bug file*, which specifies the
assertion completely and correctly, and not from `doctor`'s context type. The bug is a
config-state defect, so its author had no reason to look at what a librarian tool can reach.
Two structurally different types sharing the name `WorkspaceConfig` is what let
"`ctx.workspace`" read as sufficient without opening it.

**Workaround:** implement check 3 as a self-contained config read (locate via
`crate::config::workspace::workspace_config_path`, parse, iterate `projects`) rather than off
`ctx`, and record the worktree resolution as a fourth open decision on [[capability-proposals:CAP-7]] rather than
deciding it silently inside the check.

**Severity:** med — would not have cascaded, but the first implementation attempt reaches for
`ctx.workspace.projects`, which does not compile, and then has to guess at root resolution
with the worktree fallback invisible. Under subagent dispatch that is at least one failed
task the controller absorbs; the worktree half could have shipped as a wrong-but-green check.

**Status:** fixed-verified — [[capability-proposals:CAP-7]]'s substrate check corrected in the same commit as this
entry, before any code was written.

**Fix idea / Pointer:** [[capability-proposals:CAP-7]] in `docs/trackers/capability-proposals.md`;
`docs/issues/archive/2026-08-08-workspace-toml-mis-rooted-declared-sibling-repos-as-projects.md`
§ Resume. The general lesson is [[knowledge-log-prompt-surface-compaction-session-log:W-4]]'s, one level up: *a name is not a calibration*. [[capability-proposals:CAP-8]]'s
method note asks the next author to query the catalog for prior art before proposing; this
asks them to open the **context type** before declaring a check needs no design.

**Index row:** | F-6 | 2026-08-19 | med | substrate-drift | fixed-verified | [[capability-proposals:CAP-7]] says check 3 needs no design — but `doctor` cannot reach the `[[project]]` list at all; two same-named `WorkspaceConfig` types, and a gitignored config that a worktree silently inherits from main |
