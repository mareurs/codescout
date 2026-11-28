---
kind: entry
status: partial
title: 'A-51: get_guide guides: repo-specific text removed so every guide is repo-neutral'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-51
**Date:** 2026-11-11
**Artifact:** `src/prompts/guides/*.md`: the nine guides other than tracker-conventions, and three repo-layout lines in the session opener (`project-activation-bootstrap.md`)
**Gap:** get_guide serves each guide to every repo that runs codescout. A four-agent read-only audit classified every section of the nine other guides as keep, move or trim. Little of it was history or measurement. About 5 KB was text that only means something in this checkout: the `guide_hints_emitted` ledger internals (workspace-state, about 2.5 KB), a session-passover procedure that only the companion plugin implements, Rust field and source paths, an example path and a tag named after this project, and three lines of the session opener that assume this repo's `docs/` layout (`docs/templates/session-log.md`, `docs/trackers` for claims, the reconnaissance skill). Most of what the first grep flagged was server contract and stayed: `docs/trackers/` is the server's own default classification, and the refusal strings are emitted by the server.
**Move:** Move the repo-specific text, verbatim and under the guide's own headings, into five `docs/conventions/<topic>-derivations.md` files. Leave the rule and its trap in the guide. The guides went from 113,770 B to 108,486 B. Add `no_guide_names_a_path_or_field_only_this_repo_has` (fails on a codescout-only path or field in any guide), `src/prompts/README.md` rule 10 and one `CLAUDE.md` sentence. About 10 KB of wording trims across six guides was offered and the user chose not to take it, because tests pin many phrases and every heading. The first opener rewrite added 202 B and broke the cold p50 emission ceiling by 190 B. The final opener is 2,738 B, 54 B below HEAD, and the ceiling is not raised. Commit `110796c54`.
**Prediction:** A session in another repo no longer meets an instruction that points at a path it lacks. Agent behaviour under the shorter guides is unchanged: UNVERIFIED (N=0). Falsified if sessions that used to run the reconnaissance skill after activation stop doing so; no count was taken.
**Confidence:** low (N=0): the structure is tested; the behaviour is not measured
**Outcome:** First pass `110796c54`: gate green on the committed tree: 1,827 Python tests, 6,413 and 9,317 nextest tests, fmt and clippy (2026-11-11). Second pass `08e4e0892` (same day): a live fetch of `tracker-conventions` still named `docs/manual/`, `docs/RELEASE.md`, `resume-*` and a plan-draft paragraph, so they moved to `tracker-conventions-derivations.md` and the guard test gained five needles (`sidecar_write_through`, `docs/manual/`, `docs/RELEASE.md`, `resume-*`, `path_note_emitted_since_activation`). Gate green: 6,417 and 9,321 nextest tests. A system-prompt line committed earlier the same day (`dc0f37506`) had not been gated and failed `prompt_surfaces_reference_only_real_tools`; `08e4e0892` rewords it. Rebuilt; all ten guides fetched live and none names a repo-only path. Nothing pushed. Behaviour unmeasured (N=0).

## A-51 — get_guide guides: repo-specific text removed so every guide is repo-neutral

**Valid:** dated 2026-11-11

**Status:** shipped in `110796c54` and `08e4e0892` (not pushed); rebuilt, and all ten guides fetched live on 2026-11-11. The behaviour claim is UNVERIFIED (N=0).

**Second pass (`08e4e0892`):** the first pass left `tracker-conventions` naming `docs/manual/` (three pointers), `docs/RELEASE.md`, `resume-*` and a plan-draft paragraph, and a sidecar example named after one repo file. They moved verbatim to `tracker-conventions-derivations.md`. The guard test gained `sidecar_write_through`, `docs/manual/`, `docs/RELEASE.md`, `resume-*` and `path_note_emitted_since_activation`. `docs/plans/` is not a needle, because the `librarian` guide uses it as an example `rel_path`. A system-prompt line from `dc0f37506` had been committed without the gate and failed `prompt_surfaces_reference_only_real_tools`; the same commit rewords it.

**Symptom:** none observed in a failing run. After [[2026-11-25-a-50-tracker-conventions-guide-bug-file-procedure-removed-it:A-50]] the user asked for the same cut across every guide, because tracker-conventions had carried one repo's pattern and other guides might too, and asked that the rule be recorded so the next edit does not pollute them.

**Read-as-stranger gap:** a session in another repo reads guides that name `docs/templates/session-log.md`, `docs/trackers` as the place to verify claims, `/home/user/code-explorer`, `src/main.rs:23-25`, a Rust field name and a paragraph of ledger internals. It cannot act on any of them. The session opener (`project-activation-bootstrap.md`) is injected unchanged into every repo, so its three layout lines were wrong everywhere else.

**What the audit did not confirm:** the premise that the guides were full of repo-specific text. A grep flagged 265 matches. Nearly all were server contract: `docs/trackers/` is the server's own default classification (`DEFAULT_RULES_TOML` in `src/librarian/classify.rs`), the quoted refusals are emitted by the server, and tests pin many phrases and every heading. The real leak was rationale and examples, so the cut is 5.3 KB of 114 KB, not a halving.

**Decoration cut:** the `guide_hints_emitted` identity paragraph and most of its table row (workspace-state); the substrate paragraph (iron-laws-detail); the doctor rationale and two path cites (librarian); the passover subsection, the opening paragraph, two parenthetical asides and a project-named classifier example (librarian-runtime); the tool-author paragraph (error-handling); three pointers to this repo's files (tracker-conventions); the reconnaissance lines of the opener. P-4 burden: each is stored verbatim, under the guide's headings, in `docs/conventions/<topic>-derivations.md` (five files). The pointer for tool authors moved to `docs/PROGRESSIVE_DISCOVERABILITY.md` § Pattern 5.

**Contract moved:** the `error-handling` pull-only reason now describes a caller-facing guide. `tracker-conventions` § *Querying with the librarian* no longer names the passover pattern. New test `no_guide_names_a_path_or_field_only_this_repo_has`, `src/prompts/README.md` rule 10, and one `CLAUDE.md` sentence (5,895 of 5,900 B).

**A failure the gate caught:** the first opener rewrite added 202 B and put the cold p50 session at 15,861 B against a ceiling of 15,671 B. Two of its three edits added bytes without removing a repo-specific line, so they were reverted and the third was shortened. The final opener is 2,738 B, 54 B below HEAD (2,792 B). The ceiling is not raised.

**Eval status:** behaviour absent (N=0 graded examples). Structure present: the new test, the byte ceilings, the pinned phrases.

**Limit:** `claude-plugins/codescout-companion/hooks/subagent-guidance.mjs` keeps its own copy of the opener's Phase 0/1/2 and was not changed. The guard test lists known tokens, so it catches only leaks of those kinds. About 10 KB of wording trims across six guides was offered and the user chose not to take it.

**Recommended next move:** measure the prediction. In this repo, count the sessions that invoke `/codescout-companion:reconnaissance` before a plan or a contract change, for the days before and after the rebuild. A fall means the shorter opener line carries less than the old one, and the case for restoring it inside the byte budget.

**Prediction:** a session in another repo no longer meets an instruction that points at a path it lacks, and agent behaviour is otherwise unchanged.

**Confidence:** low. Nothing was graded; the claim rests on the structure of the text and on tests.
