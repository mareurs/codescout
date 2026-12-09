---
kind: entry
status: landed
title: Wire `audit_doc_refs` into CI for CLAUDE.md and docs/**/*.md
closed: 2026-11-28
created: 2026-05-13
entry_kind: hookify
status_since: 2026-05-24
archived: 2026-11-28
---

### H-5 — Wire `audit_doc_refs` into CI for CLAUDE.md and docs/**/*.md

**Pattern:** doc surfaces (CLAUDE.md, trackers, READMEs) cite code paths that have since been renamed, moved, or removed. The project already has a tool — `librarian(action="audit_doc_refs")` — built specifically to detect this; it's just not wired into automated enforcement.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-7]]** — CLAUDE.md cites `src/prompts/server_instructions.md` and `src/prompts/onboarding_prompt.md`, both renamed into `src/prompts/source.md`. The project's own self-referential surface ("Prompt Surface Consistency") drifted; nothing automatic caught it.
- **Cross-reference:** the project's `## Standard Ship Sequence` in CLAUDE.md (step 5) already documents running `audit_doc_refs` *post-cherry-pick*. CI promotion just makes that automatic per-PR rather than per-release.

**Proposed hookify rule:**

- **Predicate:** CI step `cargo run -- librarian audit_doc_refs --paths CLAUDE.md docs/**/*.md README.md --fail-on med` on every pre-merge build.
- **Decision:** `warn` initially (start lenient — existing drift may produce noise); escalate to `deny` once a one-time cleanup of existing drift is complete.
- **Reason text:** *"doc references a path / symbol / link target that no longer exists in the codebase. Either fix the doc or update the reference. See `librarian audit_doc_refs` output for the finding details and severity."*
- **Implementation note:** the audit tool already supports `--fail-on` thresholds and emits a tracker artifact when `emit_tracker=true`. For CI, run with `--fail-on med` and skip the tracker emit (tracker mode is for manual investigation sessions, not CI).

**Promote-when:** one more doc-vs-code drift incident lands on `master` (current count: 1 confirmed via [[codescout-usage-frictions-2026-q2:U-7]]; possibly 2+ if prior unfixed instances exist in the audit history). Concrete threshold for promotion from `proposed` to `active`:
- **warn ship:** 3 documented `audit_doc_refs` findings of severity≥med in repo doc surfaces across two months.
- **warn → deny promotion:** zero warn-stage CI false positives across one month.

**Status:** **shipped (enforcing) — 2026-05-24.** CLI subcommand `codescout audit-doc-refs` landed at `src/cli/audit_doc_refs.rs` (wired into `Commands::AuditDocRefs` in `src/main.rs`). CI job `audit-doc-refs` added to `.github/workflows/ci.yml` running on every PR + push to `master`/`experiments`. Gate is now **`--fail-on high`**: any new hi-severity drift fails the build. The previously-blocking historical drift (`docs/adrs/2026-05-13-semantic-anchors-qdrant-payload.md (deleted; git log --all -- docs/adrs/2026-05-13-semantic-anchors-qdrant-payload.md finds it)` citing the since-refactored `src/embed/index.rs`) was reconciled by dropping the specific path from the smoke-test verification narrative while preserving the verification claim. Full-tree audit at master HEAD: 0 high-severity findings. F-9 captured a separate drift between docs and code: `fail_on` accepts `med`/`low` in docs but the engine only honors `high`/`any`/`never`; CLI surface restricted to verified values for this session.

**Notes:**
- The audit tool already classifies findings as `verdict ∈ {missing, ambiguous_basename, resolved_basename}`. CI should only fail on `verdict=missing severity≥med`; `ambiguous_basename` is informational (could be a basename collision; not necessarily wrong); `resolved_basename` is OK.
- Once active, this hook closes the loop on [[codescout-usage-frictions-2026-q2:U-7]] by making the failure mode loud at PR time instead of session time. The companion to [[codescout-pika:H-3]] (which catches tool-name drift in companion surfaces): [[codescout-pika:H-5]] catches path/link/symbol drift in doc surfaces.

**Valid:** dated 2026-09-02

**Re-measured 2026-09-02, and the load-bearing figure is now false.** The wiring verifies:
`Commands::AuditDocRefs` at `src/main.rs:204`, CLI at `src/cli/audit_doc_refs.rs`, CI job
`audit-doc-refs` at `.github/workflows/ci.yml:601` running
`./target/release/codescout audit-doc-refs --no-emit-tracker --fail-on high --json --project .` at
`:626`. **What does not hold is *"Full-tree audit at master HEAD: 0 high-severity findings"*.**

`librarian(action="audit_doc_refs")` today: 1796 files, 59901 refs, **4 high-severity**, all in this
project. They split two and two, and the split is the finding:

| finding | verdict |
|---|---|
| ~~`docs/manual/src/tools/ast.md:4` → `src/tools/ast.rs`~~ | **RETRACTED — was not drift.** Page deleted 2026-09-02, finding gone |
| `docs/socraticode-borrow-tracker.md:34` → `src/tools/usage.rs` | **not drift either** — the path is named inside a backlog item *describing work on that file* |
| `docs/PROBES.md:146` → `src/serve` | **false positive** |
| `docs/PROBES.md:146` → `src/lsp/m` | **false positive** |

**The "genuine" column above was wrong when first written, and the error is worth more than
the correction.** `ast.md:4` was graded *genuine — path does not exist* by checking whether
`src/tools/ast.rs` resolved, **without reading the sentence containing it**. That sentence was a
tombstone: *"Removed 2026-09-01. … `src/tools/ast.rs` was deleted along with them … This page is
kept as a redirect because older docs, plans and session logs link to it."* The page was a
deliberate redirect with four inbound links, not stale drift — **so the classification reproduced,
by hand, the exact defect it was classifying.** Same for `socraticode-borrow-tracker.md:34`, where
the path sits in a work item *about* that file.

**So all four findings are one defect and none is drift:** `audit_doc_refs` cannot distinguish
**mentioning** a path from **citing** one, which makes the sentence *"X was deleted"*
unrepresentable about `X`. Removal notices, truncation examples and historical work items are all
unwritable under the gate. `IC-6`, both halves — no escape for the inline case, and the escape that
does exist (`<!-- audit-doc-refs:ignore -->`, `parser.rs:447`) is scoped to the next **heading**, so
it cannot name one token: applying it to `PROBES.md`'s section would silence **27** real refs in the
one document whose job is telling you which instrument to trust.

**Resolution taken 2026-09-02 (operator's call, after the correction was put to them):** `ast.md`
deleted outright rather than marked — file and catalog row via `artifact(action="delete")`, since it
was a catalog `doc` artifact and a `git rm` would have orphaned the row; `SUMMARY.md`'s TOC entry
removed with it. **Left untouched deliberately:** the two inbound references in
`docs/issues/archive/2026-09-01-listfunctions-and-listdocs-are-unregistered-tools.md:185` and
`docs/superpowers/plans/2026-03-01-docs-full-audit-plan.md:54,573` — an archived bug file and a
completed March plan are historical snapshots, and this repo's archive rule is that rewriting them
to satisfy a linter falsifies the record. Also untouched: `tests/e2e/harness.rs:359`, whose doc
comment names the deleted tool in the same mention-not-citation way and is correct as written.

**Still open:** the three remaining findings, all needing a parser change rather than a doc change.

**The two false positives are a parser defect, not doc drift, and they are self-referential.**
`PROBES.md:146` mentions `src/serve` and `src/lsp/m` **as quoted examples of truncated paths** —
illustrating a `claude-plugins` bug where a 200-char `args` cut destroys the path it was preserving.
`audit_doc_refs` has no escape for *mentioning* a path, so it read the examples as citations and
graded them high. That is CLAUDE.md § *Parsers Over a Namespace*, no-escape half, verbatim: *"a
documentation example of citation syntax counted as a real citation"* — and it lands on the check
this intervention gates CI with.

**Consequence, and it is not recorded anywhere else:** CI gates on `--fail-on high`. If its
`--project .` scoping sees what this run saw, the gate is either failing on two unfixable findings
(unfixable because the doc cannot cite the example any other way) or its scope differs from the
default paths in a way nobody has written down. **Not resolved here** — my run used default paths
rather than CI's exact invocation, so the honest claim is *the figure moved from 0 to 4 and two of
the four cannot be fixed by editing the doc*. Establishing whether CI is currently red is the next
step and needs the CI invocation run verbatim, not this one.

**Also observed:** `scan_meta.degraded: true`, `lsp_languages_degraded: ["rust"]`, cause
`lsp_behind_index` — which `HY-6` already records as a flag that reports a live LSP as offline. The
four findings above are `file_path` refs and do not depend on the LSP, so the degradation does not
undercut them; it would matter for symbol refs.
