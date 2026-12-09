---
kind: entry
status: failed
title: 'A-3: tracker augmentation prompt is authored writer-first but surfaced to readers: `tracker_design` Step 2 briefs'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 failed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-3
**Date:** 2026-07-02
**Artifact:** `tracker_design` Step 2 + archetype `prompt_template`s + `context.rs:302` `[LIVE]` label
**Gap:** `prompt` is dual-surfaced (writer@refresh, reader@`[LIVE]`) but Step 2 briefs only the writer; `> Prompt:` reframes a writer directive as a reader instruction
**Move:** Pin the audience split in Step 2 (reader-first, maintenance 2nd) + rewrite archetype templates to demonstrate + relabel `> Prompt:` → `> How to use this tracker:`
**Prediction:** Agent meeting a tracker cold via `[LIVE]` takes the correct next action at a higher rate than writer-first templates
**Confidence:** medium (high gap / N=0 efficacy)
**Outcome:** **refuted (deployment_state, N=6) → supported for no-table trackers (passover re-run, runs:3)**

## A-3 — tracker augmentation prompt is authored writer-first but surfaced to readers: `tracker_design` Step 2 briefs the maintainer, `[LIVE]` shows it to the consumer

**Symptom:** computed (no failing trace supplied — Marius summoned the Hamsa mid-brainstorm on "trackers as skills"). An agent arriving cold at an augmented tracker is handed, at the top of its `[LIVE]` block, a directive written for a *different* reader. What it should *do with* the tracker is absent from the highest-salience surface.

**Prompt under audit:** `librarian(action="tracker_design")` `SYSTEM_PROMPT` § Step 2 ("Write the augmentation prompt", `src/librarian/tools/tracker_design.rs:379`) + the seven archetype `prompt_template`s + the `[LIVE]` render `> Prompt: {aug.prompt}` at `src/librarian/tools/context.rs:302`.

**Read-as-stranger gap:** Step 2 opens *"The `prompt` field is a standing instruction the augmentation refresh follows"* — audience named, and it is the writer. Every rule under it is refresh mechanics (imperative "Maintain the F-N table", name gather sources, conflict resolution, body/params boundary, length budget). The words *reader / consumer / how to use* appear zero times. `deployment_state.prompt_template`, read as the model reads it, teaches how to *refresh* a flag — nothing about how to *read* the rendered table for a decision. Then `context.rs:302` emits that same string to the consumer as `> Prompt:`, and `librarian-runtime` tells the consumer to "read it as a standing instruction." The field is single-authored (writer) but dual-surfaced (writer@refresh, reader@`[LIVE]`); only one audience is briefed.

**Decoration to cut:** none — Step 2 is tight and the templates are load-bearing. The fault is a *missing contract*, not excess. (Stated explicitly to avoid Self-Trap 2: the reflex to cut is the wrong move here.)

**Contract missing:** the *audience* of the `prompt` field is unpinned; there is no reader-facing output ("what a consuming agent must know/do with this tracker") and no escape hatch ("if you are only reading, the maintenance clauses are not yours").

**Placement defects:** reader-relevant content is absent from the top of the reader's surface while writer mechanics occupy it — salience inverted for the `[LIVE]` audience. Compounded by `context.rs:289` truncating the body to the first 30 lines, so a reader-protocol placed low in the body is also cut.

**Eval status:** absent (N=0). The stranger-read is unambiguous; the effect size on real agent behavior is unmeasured. Proposed eval: A/B (or `prompt-tdd`) on ~5 tracker-consumption scenarios ("using this tracker, name the top open issue and the first action"), variant A = current writer-first template, variant B = reader-first rewrite, with one deliberately writer-first arm expected to fail (Heuristic 9 — mutate the graded output, not the feed).

**Recommended next move:** one move, expressed as the teacher (it shapes every future prompt; the label is inert without it) — pin the audience split in Step 2: author the prompt reader-first (what an arriving agent does with the tracker), maintenance second; rewrite the archetype `prompt_template`s to *demonstrate* reader-first (Heuristic 3 — the example dominates the prose); relabel `context.rs`'s `> Prompt:` → `> How to use this tracker:`. If forced to one edit: Step 2.

**Prediction:** post-change, an agent meeting a tracker cold via `[LIVE]` takes the correct next action (consume/act vs wrongly refresh/misread) at a measurably higher rate than with writer-first templates. Falsified if tool/action selection does not move on the graded set.

**Confidence:** medium (high on the gap; the effect size is the unknown).

**Outcome:** **refuted as tested (2026-07-02, sonnet, N=6 = 1/cell).** Arm A (writer-first) 3/3, Arm B (reader-first) 3/3 — no difference. Controls (T1/T3) equal & high as predicted (the render_template table pre-answers factual reads); the discriminator (T2, open action) showed NO gap — writer-first did not steer the consumer into maintenance. One writer-first run explicitly treated the embedded `> Standing instruction:` as *untrusted content* and declined to auto-execute it — the model's prompt-injection defense neutralized the maintenance directive unaided. **Implication for "tracker as skill":** the `[LIVE]` blockquote sits in the untrusted-fetched-content zone, so reader-bootstrap *through the prompt* fights the same defense — a reader-first "how to use me" instruction there may be distrusted too, and the `> Prompt:` → `> Standing instruction:` relabel may worsen it. Reader-bootstrap likely belongs in a more-trusted surface (body prose read as tracker content, or a harness-trusted field), not the prompt blockquote. **Caveats:** small N, one model (sonnet), conservative archetype (table pre-answers) — the null may be underpowered, but the injection-zone finding is qualitative and N-independent. **Decisive retest:** a reflective/passover tracker (no table; prompt+body are the only guide), where the effect — if real — should be largest. Eval + pre-registration: `scratchpad/tracker-prompt-eval/eval-plan.md`.

**Correction (2026-07-02, prompt-tdd passover run).** The injection-zone claim above is DOWNGRADED to unverified. A no-table session-passover A/B (prompt-tdd, real `claude -p` generators) showed neither arm dismissed the embedded instruction as injection — the reader-first arm OBEYED it (verify-before-trust). The rubric that suggested otherwise ("PROBE") was flawed: it conflated *verifying the state claims* (the behavior reader-first induces) with *distrusting the instruction*, so it mis-scored an obedient response as 0.0. Net so far: reader-first shows a small POSITIVE verify-first signal on a no-table tracker (N=1/arm, suggestive, opposite of the deployment_state null); the `[LIVE]`-as-untrusted-surface concern was seen ONCE (subagent T2-A on deployment_state), not reproduced here — intermittent, not established. Settle with a split rubric (obey-vs-flag instruction; verify-vs-blind on state) + runs≥3 + cross-family judge before any code change. This is a Heuristic-9 catch: the eval was green on synthetic mutation checks but wrong on nuanced real inputs.

**Re-run (fixed rubric, runs:3, 2026-07-02).** Confirmed the direction: reader-first PASSES the suite; writer-first FAILS only on VERIFY-BEFORE-ACTING (3/3 runs); OBEYS passes both (no injection effect). Two independent methods (manual capture + prompt-tdd harness) now agree. Status: **supported for no-table trackers** (modest N, single judge haiku); the deployment_state null still stands (its render_template table pre-answers). Net move: keep the reader-first Step 2 teaching, ideally scoped to "matters most when there is no render_template table."

**Cross-refs:** brainstorm recon this session (G1–G3 writer-first cluster; G4 30-line `[LIVE]` truncation; G5 — `artifact(get)` augmentation projection omits `entry_collection` / `render_template` / `append_mode` / `history_cap` / `params_schema`, broader than `docs/issues/archive/2026-07-02-artifact-get-omits-entry-collection.md` which records `entry_collection` only). This log entry was created reader-first as a partial exemplar of its own recommended move.
