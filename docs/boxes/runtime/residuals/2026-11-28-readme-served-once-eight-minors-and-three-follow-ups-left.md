---
kind: entry
status: open
title: 'Readme served once: eight minors and three follow-ups left open by the whole-branch review'
created: 2026-11-28
entry_kind: residual
log:
- '2026-11-28 open created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
status_since: 2026-11-28
---

**Source:** the final review of `docs/superpowers/plans/2026-11-28-box-readme-served-once.md` (design `docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md`). Critical: none. The two Important findings are fixed (`25d763471`, `f2cffdab2`). The minors stay open:

1. The over-budget finding says "cut the readme body"; for a box that inherits, the remedy is an empty `## <heading>` that drops an inherited section (`check.rs`, `render_text`).
2. A box made from a template given by path keeps a full copy and names a template that nothing holds, so every `check` prints "template X not found" (`new.rs`, `check.rs`).
3. `docs/boxes/knowledge/adr/scripts/check.py` reads `Anchor line limit: N.` from the box file; the box no longer holds the line. The default 500 equals the template's value, so nothing differs today.
4. A concurrent `codescout box` write can undo a compaction re-arm: `GuideLedger::persist` writes the whole map, last writer wins.
5. Inherited sections print after the box's own sections, so `## Entry template` prints before the rules in `adr`, `recon` and `runtime`.
6. `own_body` (`new.rs`) matches `## Entry template` exactly; `compose` matches headings trimmed and case-insensitive.
7. `runtime/residuals` lost its only description of `wontfix`.
8. The reviewer declined to judge: the session id of native `Bash` after `/clear`; a subagent's own compaction; `output_bytes` on the script and check paths; sessions whose binary predates `rb.sh`.

**Follow-ups:** `runtime/open-issue-work-queue` is 3293 bytes against the 3000-byte cap (a finding of `check`). Seven days after the release, rerun the measure of the design ("Measured on 2026-11-28": 750 repeat opens, about 1.5 MB) and file the result in `knowledge/horizon`; `call:box` rows now carry `output_bytes`. The audit idea is the horizon entry `2026-11-28-a-box-audits-itself-it-names-the-text-its-readme-repeats`.
