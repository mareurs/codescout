---
kind: entry
status: done-archived
title: 'BL-49: `workspace(post_compact)` flushes LSP without prewarming'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-49
**Task:** `workspace(post_compact)` flushes LSP without prewarming — next nav call pays cold start and can blow the 60s timeout, while its hint promises no disruption
**Status:** done-archived
**Status note:** **done-archived** 2026-09-13 — bug is `mitigated` + archived. Prior detail retained: **partial** — hint + manual fixed; diagnosis corrected in 3 places. Its prescribed fix (a) was a NO-OP for its own Rust repro (`PREWARM_LANGUAGES` is JVM-only), and a mux keyed by workspace keeps the server warm across sessions, so the cold window is far narrower than filed. The actually-false sentence is cross-repo (`session-start.mjs:339`) and still emitting — stays open for that. Hint fix `ff90ce41`, patch-id `9da21228d4392923`; **observed live** in the running release binary on 2026-08-30 when `workspace(post_compact=true)` returned the new text after a compaction — first sighting in the wild, so this row reports it rather than inferring it from source
**Bug:** [[2026-08-28-post-compact-flush-leaves-first-nav-call-to-pay-cold-start]]
**Phase:** 2
**Next:** CLOSED — bug [[2026-08-28-post-compact-flush-leaves-first-nav-call-to-pay-cold-start]] is `mitigated` and archived (2026-08-28-post-compact-flush-leaves-first-nav-call-to-pay-cold-start.md). Row said `partial`.

### BL-49 — `workspace(post_compact)` flushes LSP without prewarming

**Status:** partial — hint + manual fixed (`ff90ce41`, patch-id `9da21228d4392923`), observed live in the release binary 2026-08-30. Its originally-prescribed fix was a no-op for its own repro. Stays open only for the cross-repo false sentence at `session-start.mjs:339`, which is still emitting.

**Valid:** dated 2026-08-29

`docs/issues/archive/2026-08-28-post-compact-flush-leaves-first-nav-call-to-pay-cold-start.md`. The next
navigation call pays cold start and can blow the 60s tool timeout, while the tool's own hint
promises no disruption. The misleading hint is the worse half: latency is survivable, a hint that
rules out the real cause ends the search for it.

**Worked 2026-08-30 — and the reproduction changed the fix, as the rule predicts.**
Running the record's own `## Resume` protocol before reading its `## Fix` section found
three independent defects in the diagnosis:

1. **Fix (a) was a no-op for this bug's own reproduction.** `PREWARM_LANGUAGES`
   (`src/lsp/mod.rs:25`) is `&["java", "kotlin"]`; the reported failure is Rust. "Make
   the flush path do what the activate path already does" would have changed nothing
   observable and closed the bug — the `bug-fix-session-log:W-66` shape.
2. **A workspace-keyed mux relocates the trigger.** `rust-analyzer` runs under
   `codescout mux --socket codescout-rust-mux-<hash>.sock --idle-timeout 180`, not under
   the server that uses it, so `shutdown_all` drains this server's clients and the
   language server survives. Measured: 18 minutes after a flush, with zero intervening
   LSP calls, `references` returned immediately and spawned no new process — served by a
   mux a *different session's* server had started. The record's Environment note reads
   the concurrent sessions as **contention**; they are the opposite.
3. **Fix (b) targets a sentence not in this repo.** The tool's hint promised nothing
   about cost; *"no disruption to the session"* is
   `claude-plugins/codescout-companion/hooks/session-start.mjs:339`.

Shipped the cheap half: the hint now prices the flush (cost, the condition that removes
it, and `re-run` as remedy), the manual's two stale passages are fixed, and the block
quoting the hook is left verbatim under a warning — a manual that quotes a hook has to
match the hook. One test, written and confirmed RED first, asserting the remedy and the
shared-server caveat rather than a latency.

Deferred the prewarm on stated grounds rather than by omission, and left the cross-repo
sentence named with its exact replacement. **This entry stays open for that sentence**,
which is the half this record itself calls the worse one.
