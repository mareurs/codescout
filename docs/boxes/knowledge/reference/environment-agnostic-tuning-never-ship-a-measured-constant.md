---
kind: entry
status: new
title: 'Environment-agnostic tuning: never ship a measured constant as a default (checked 2026-12-14)'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 new created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
anchors:
- src/retrieval/config.rs sha256:9fbb203046a38085e96f84ab4789644d6622a3baa0b1dd73990fa1ecdde1de7c
- src/lsp/mod.rs sha256:3b23e353a64e8dd3ab0f3047b141ce93a27c4c7dc08265b96370d4014b9f0a02
- .env.example sha256:0d361d579555f67e3d825ca63a6b2d569cb8997fda83148b21aa9e0f6a6e0bd5
- docs/trackers/archive/release-promotion-session-log.md sha256:8ee222177ed9b96ad017cc6b8cec7c8949ff64623cec9ae8eb7a80b897cb5cec
---

**Moved from the topic `conventions` on 2026-12-14.** Every identifier, path and constant below was checked against the tree that day; a line says so where it records a measurement that was not repeated.

Sibling of Agent-Agnostic Design, and the same question one layer down: users run **different models, different hardware, different corpora**. A number we measured is an observation about *our* setup, never a default for theirs. We can only ever test for us.

- **A threshold expressed in the units of a third-party model's output is model-specific by construction.** `RERANK_MIN_SCORE = -5.0` was the worked example (the constant is no longer in the tree; the reasoning stands): sensible for a logit-emitting reranker, provably inert against TEI's sigmoid `[0,1]`, and no single value spans both. Same trap for `*_BOOST`, `*_WEIGHT`, overfetch multipliers, latency budgets, and batch sizes.
- **Prefer scale-free forms.** Relative/rank rules (top-k, fraction of the top score, percentile of the observed batch), ratios between values we measured in the same run, or "keep everything above the largest gap in this batch". These carry no assumption about the scale, so they survive a model swap.
- **When a constant is unavoidable, default to INERT and make the active value opt-in.** Nobody should inherit our calibration silently. A filter that is off by default and documented as needing calibration is honest; one preset to our number quietly degrades every other setup.
- **A scale-free form does not conjure signal that is not there.** 2026-08-07: `cross-encoder/ms-marco-MiniLM-L-6-v2` (22M params, MS MARCO, lexically driven) scored a hedged correct answer at `1.05e-5` and an absurd one at `1.14e-5` (recorded then, not re-measured) — overlapping bands, so *no* rule, absolute or relative, separates them. Check that the bands separate at all before shipping any filter, and ship the probe so the user can check on their model.
- **Ship the calibration probe, not the calibration.** Give users the four-tier measurement (directly-answers / same-domain / tangential / unrelated, the middle tier adversarial), state what our model measured *labelled with the model name*, and let them derive their own value. See F-13 in `docs/trackers/archive/release-promotion-session-log.md` for why a two-point probe is not enough to characterise a scale.

- **Classify before flagging — one of these three classes is in scope, not all `unwrap_or`s.**
  1. *Compatibility constants* — a wrong value means **broken**, not degraded, and there is nothing to calibrate. `model_dim` has no baked-in default any more: `RetrievalConfig::model_dim` is an `Option<usize>` (absent or unparsable `CODESCOUT_MODEL_DIM` is `None`, "the model is the authority"), and the few call sites that still need a concrete `usize` fall back to `DEFAULT_MODEL_DIM = 768` (`src/retrieval/config.rs`), which must match the embedding model or nothing works. **Out of scope.**
  2. *Degradation deadlines* — a wrong value costs one slower or coarser call and self-heals on the next. `LSP_FIRST_CALL_BUDGET` (2 s, `src/lsp/mod.rs`): over budget, callers fall back to tree-sitter marked `"lsp": "warming"` while the start continues detached. **Out of scope**, provided the fallback is documented at the constant.
  3. *Tuning constants* — a wrong value silently returns **worse results**, with no error and no self-healing, and the value was calibrated against a specific model / corpus / hardware. **The only class the rule targets.**
  Discriminating question: *would a wrong value raise an error, or quietly degrade output?* Quietly degrade ⇒ in scope. Swept 2026-08-07, not re-swept since: exactly one in codescout (`bm25_boost`, still in `src/retrieval/config.rs`), four in researcher (all in `src/config.rs` of the sibling repo `../researcher`).
- **Labelling is a legitimate fix, and usually the right one.** The rule is not "no constants", it is "no *unlabelled* constant presented as a universal default". A number that names the model/corpus/hardware it was measured on and points at the probe that re-derives it has discharged the obligation; changing the value is a separate decision needing its own evidence. Worked example of the fixed shape: the `CODESCOUT_BM25_BOOST` block in `.env.example`. **A contradiction between two labels is the tell that neither was written as an observation** — `.env.example` said "Tuned to 3.0", `.env.gpu` said "5.0 was the measured peak (35/75)", and both were true of different sweeps. Both files, and `.env.amd`, now carry one label (3.0 the default, 5.0 the peak at 35/75, re-sweep with `scripts/sweep-bm25-boost.sh`).
