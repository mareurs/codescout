---
id: a150497695fd3cbf
kind: tracker
status: archived
title: Structural Debt — post-690-commit refactor stream (SD-N)
owners:
- marius
tags:
- refactoring
- structural-debt
- code-smell
- librarian
- audit-doc-refs
topic: refactoring
archived_on: 2026-11-24
entry_high_water_SD: 11
entry_prefix: SD
expects_augmentation: docs/augmentations/docs-trackers-archive-structural-debt-refactor.yaml
---

## Why this exists

The `experiments` branch carries 690 commits ahead of `master` — 647 files,
+111,476 / −6,311; in `src/` + `crates/` alone 203 files and +44,070 / −4,966.
The mass landed in one subsystem: `src/librarian/` roughly doubled, adding
`src/librarian/catalog/gc.rs` (1244), `src/librarian/tools/merge_worktree.rs`
(970), `src/librarian/catalog/graft.rs` (753),
`src/librarian/tools/link_scan/` (~1260),
`src/librarian/tools/append_entry.rs` (401),
`src/librarian/tools/constitution_check.rs` (381),
`src/librarian/catalog/worktree.rs` (185),
`src/librarian/catalog/entry_cite.rs` (130), while
`src/librarian/tools/doctor.rs` grew by 2454 lines.

That is the youngest, least-settled code on the branch. This tracker holds the
structural findings from reading it — the ones that survive a "name the
structural defect in one sentence" test. It does **not** hold bugs (those are
`docs/issues/`), tool frictions (`U-N`), or plan-vs-reality drift (`F-N`).

**`SD-N` is work-stream-scoped, not a durable taxonomy slot.** Per
`docs/TAXONOMY.md` § *Work-stream-specific prefixes*, a new project-wide prefix
must be earned. If this stream outlives itself, promote it then; until it does,
the prefix lives here and nowhere else.

## Boundary with the sibling trackers

- **`docs/trackers/legibility-backlog.md`** (`cd886c414f6751b4`) owns
  over-budget function bodies ranked by observed usage.db cost. It is written
  by `librarian(action="legibility_scan")`, not by hand. SD entries **cite** it
  and never duplicate its rows. It was last written ~2026-05-09 and is stale;
  a `write=true` scan refreshes it.
- **`docs/issues/`** owns anything with a reproduction and a wrong output.
  An SD entry that turns out to produce wrong behaviour is promoted to a bug
  file and its SD row flips to `superseded` with the bug path recorded.

## Method — the discipline this stream runs under

One transformation per commit; tests green after every single move; behaviour
preserved, period. A new parameter, branch, or output in the diff means it
stopped being a refactor.

**Baseline, recorded before the first move** (`1911af3d`):

- `cargo test --workspace` — **3818 passed / 0 failed / 50 ignored**
- `cargo clippy --all-targets -- -D warnings` — clean
- `cargo fmt` — clean
- `codescout audit-doc-refs --fail-on high` — exit 0 over 945 files

**The baseline's own caveat, which is load-bearing:** 3818 is the count for the
**default feature graph**, not for the repo. `src/dashboard` tests are filtered
out unless `--features dashboard`, and every `#[cfg(feature = "server-stack")]`
test is compiled by no lane at all. A refactor touching either moves code its
baseline does not cover, and the suite stays green throughout. Any SD entry in
those areas must state which lane actually built its tests.

## Findings

One `### SD-N — <title>` section per entry, below. **The heading is what makes the entry citable** — `link_scan` binds a token to a `## <ID> — <title>` heading and to nothing else, so an entry that lives only in a params row can never be cited, however complete the row is.

**There is no rendered table in this file.** An earlier version of this note said the live table was "rendered from params at the top of the file". That was false in two ways: nothing writes `render_template` output to disk (it is projected into `librarian(action="context")` only), and this body carried no `### SD-N` sections either — so all 11 entries were uncitable while the note claimed both surfaces existed. Corrected 2026-08-18; mechanism in `docs/issues/archive/2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token.md`.

Each section carries the entry's disposition and its load-bearing measurement. The full `evidence` / `fix` / `notes` bodies live in `params`, which is machine-local and git-ignored — that gap is SD-11's own subject, and [[2026-11-26-bl-29-append-entry-writes-catalog-only-state-so-the:BL-29]]'s. Read one with `doc(action="get", id="38a17e4acf1f1fa1", entry_filter={"id": {"eq": "SD-10"}})`.

### SD-1 — Archiving a bug file orphans its citations in Rust source; the doc-refs gate is markdown-only

**Kind:** coverage-gap · **Severity:** med · **Status:** fixed · **Closed by:** `experiments:53796432` (sweep) + `experiments:450880c7` (gate) + `experiments:63b279ed` (bare-prose widening)

111 unique bug files cited across 94 `.rs` files: 10 live, 95 moved to `docs/issues/archive/` with the citation left behind, 6 existing nowhere — 86% stale over 260 occurrences. The first figure (7 paths / 12 occurrences) was wrong by an order of magnitude, and the method is why: it came from running the markdown auditor over `--paths 'src/**/*.rs'`, which reads `tokio::sync::Semaphore` as a link. A second silent undercount the same day — a default-mode `grep` capped at 50 where `mode="files"` showed 266. The gate now reads documentation nodes from every grammar codescout has, as `get_ts_language`'s third consumer, with one predicate (`kind().contains("comment")`) covering all nine and one explicit special case for Python docstrings. Findings cap at med behind `cap_code_comment` so a contributor cannot break CI via a comment they never touched. Residual never-existed citations split out as SD-8; residual false positives as SD-9.

```params-entry
{"closed_by":"experiments:53796432 (sweep) + experiments:450880c7 (gate), not-yet-on-master","evidence":"CORRECTED 2026-08-15 — the first figure was wrong by an order of magnitude. Enumerated directly rather than via the audit tool: 111 unique bug files cited across 94 .rs files; 10 still live at docs/issues/, 95 moved to docs/issues/archive/ with the citation left behind, 6 exist nowhere. 86% stale, 260 total occurrences. The original 'measurement' said 7 distinct paths / 12 occurrences, and the method is why: it came from running audit_doc_refs over --paths 'src/**/*.rs', a markdown parser applied to Rust, which never turns most citations into findings. A second near-miss the same day: a default-mode codescout grep silently capped at 50 matches, and only mode='files' revealed 266. Two silent undercounts from two different tools in one sitting.","fix":"(a) DONE — experiments:53796432, not-yet-on-master. All 95 repointed at docs/issues/archive/; verified by a symmetric 236+/236- diff across 86 files, a post-sweep re-classification (live=10 stale=0 gone=6), an archive/archive check returning zero, and an unchanged 3818/0/50 baseline. (b) DONE — experiments:450880c7, not-yet-on-master. The gate now reads documentation nodes from every language codescout has a grammar for, so the next archive wave cannot silently re-open this. No new abstraction was built: get_ts_language is the documented single source of truth for language resolution and this is its THIRD consumer, so there is no per-language code — one predicate, kind().contains('comment'), covers all nine grammars, proved for all ten language keys by every_supported_language_yields_its_doc_text. Python needed a second SHAPE (docstrings are string literals, not comments) and got one explicit gated special case with three tests. Live: 947 -> 1390 files, 50206 -> 51833 refs, exit 0. Findings cap at med (cap_code_comment, beside cap_released_history) so a contributor cannot break CI via a comment they never touched — VERIFIED firing in production on src/fs/mod.rs, two of three findings carrying severity_reason=code_comment_capped. A follow-up widened coverage from backticked paths only to bare prose (experiments:63b279ed): of 699 in-source docs citations only 140 were backticked, so the first cut saw a fifth of them. (c) SPLIT OUT as SD-8 — 3 residual citations that exist NOWHERE, needing individual judgment rather than a rule: 2026-03-24-kotlin-lsp-concurrent-instances.md (pruned as a dupe in c6184884; CLAUDE.md makes the gotchas memory canonical, so that comment should cite the memory), 2026-07-13-semantic-search-misleading-stack-error-on-missing-env.md, and an elided '2026-07-13-test-env-access-ub-...md' that is prose shorthand, not a path.","notes":"Running the markdown auditor over --paths 'src/**/*.rs' is INVALID as a measurement and was discarded: the parser reads tokio::sync::Semaphore as a link, yielding 33105 refs / 2518 'broken' that mean nothing. It is what produced the bad 7/12 figure. Scope guard on the sweep: 3 of the 260 occurrences are FABRICATED test fixtures (2026-01-01-x.md, 2026-01-01-y.md, 2026-08-07-example.md); they were safe by construction rather than by care, because the substitution list held only paths that actually exist under archive/. SD-6 is the same root cause on a machine-readable surface and is already fixed.","sites":["src/librarian/tools/audit_doc_refs/code_comments.rs (new)","src/librarian/tools/audit_doc_refs/mod.rs:161-168 (DEFAULT_AUDIT_GLOBS)","src/librarian/util.rs:79","src/embed/ast_chunker.rs","src/librarian/preview/headings.rs","src/ast/parser.rs","src/embed/preflight.rs","src/tools/config/tests.rs"]}
```

### SD-2 — The LIKE-escape law has two implementations and one guard

**Kind:** law-leak · **Severity:** med · **Status:** fixed · **Closed by:** `experiments:31609aa5`

The Rust side had `escape_like_pattern` (`src/librarian/util.rs`) with 5 tests and a DRY gate asserting the idiom appears exactly once. The SQL side had a nested triple-`REPLACE` form verbatim at 4 sites, no guard, held together by "mirrors" comments. All 4 were CORRECT — maintenance debt, not a bug, and past the rule of three. The duplicated unit turned out LARGER than the row first described: the `|| '%' ESCAPE` tail is shared too, so what was copied four times is the whole strict-descendant predicate. Extracted as `descendant_path_like(root_expr)` beside `escape_like_pattern`. A const would not serve — `catalog::worktree::covering_conn` escapes a per-row COLUMN while the others escape a bound parameter, which is the entire reason a second SQL implementation existed. Nested-`REPLACE` occurrences across `src` went 5 → 1; mutation-verified twice, once by accident when the new gate caught the characterization test's own expected literal.

```params-entry
{"closed_by":"experiments:31609aa5, not-yet-on-master","evidence":"Rust side: escape_like_pattern (src/librarian/util.rs:26), 5 unit tests, plus a DRY gate like_escape_idiom_is_not_inlined_outside_helper asserting the idiom appears exactly once in the tree. SQL side: a nested triple-REPLACE haystack-escaping form, verbatim at 4 sites, no guard, held together by 'mirrors' prose comments. The gate's own doc comment names the exclusion honestly — it is not blind, it simply covers one of two implementations. All 4 sites are CURRENTLY CORRECT: this is maintenance debt, not a bug. 4 occurrences is past rule-of-three.","fix":"DONE — experiments:31609aa5, not-yet-on-master. The duplicated unit was LARGER than this row first described: the '|| /% ESCAPE' tail is shared too, so what was copied four times is the whole strict-descendant predicate, not just the escape idiom. Extracted as descendant_path_like(root_expr) beside escape_like_pattern, so the two halves of one law live together. A const would not serve, because catalog::worktree::covering_conn escapes a per-row COLUMN while the others escape a bound parameter — that asymmetry is the entire reason a second SQL-side implementation exists. New gate sql_descendant_like_is_not_inlined_outside_helper enforces the SQL spelling; the Rust gate could not, since it greps a Rust call signature. Structural delta measured: nested-REPLACE occurrences across src went 5 -> 1.","notes":"The project's own memory platform-law-leaks-at-call-sites names this exact tell: a comment saying 'mirrors' / 'same as' / 'kept in sync with' is a co-change contract enforced by prose. Sweep found 50 such markers in 35 files — most are benign behavioural analogies, so the detector needs a second cut. Positive template to copy: src/prompts/mod.rs:146 names its enforcing test (prompts::tests::guide_topics_have_bodies), and descendant_path_like now follows it. Behaviour preservation is PROVEN, not asserted: descendant_path_like_reproduces_the_pre_extraction_sql_exactly pins the exact pre-refactor string whitespace-included and passed first try, with three property tests covering escape order, strict-descendant anchoring, and operand interpolation. Mutation-verified twice — once deliberately (re-inlining the DELETE site made the gate fail and name the file), and once by accident when the gate caught my own characterization test's expected literal, a real second occurrence found in the commit that introduced the guard.","sites":["src/librarian/util.rs (descendant_path_like — the one spelling)","src/librarian/tools/merge_worktree.rs:72 (converted)","src/librarian/tools/merge_worktree.rs:84 (converted)","src/librarian/catalog/worktree.rs:87 (converted — the COLUMN case)","src/librarian/tools/worktree.rs:182 (converted)"]}
```

### SD-3 — The four librarian `::call` handlers are the measured friction

**Kind:** over-budget-body · **Severity:** med · **Status:** superseded (by SD-10)

`legibility_scan` ranked `get.rs::call` (482 lines), `context.rs::call` (379), `find.rs::call` (327) and `update.rs::call` (272) all at score 68, tier 1, over the 2500-token budget. `get.rs` was the clearest case: a 482-line `call` above which sit four helpers totalling 34 lines — the cheap extractions were taken, the ones that would have cost thinking were not. Superseded by SD-10, whose mandated reading FALSIFIED this hypothesis: the duplication was real, elsewhere, and already broken.

```params-entry
{"closed_by":"SD-10","evidence":"legibility_scan ranks all four at score 68, tier 1, over the 2500-token budget. get.rs is the clearest case: a 482-line call above which sit four helpers totalling 34 lines (resolve_file_path 6, find_heading_section 5, slice_lines 8, apply_soft_cap 15) — the cheap extractions were taken, the ones that would have cost thinking were not. Nine top-level comments in 482 lines, clustered at three named phases (overlay hint :300, provenance keys :354, custom frontmatter :479).","fix":"DISCHARGED, and the premise is FALSIFIED. All four bodies read in full at 1d22b715. The four do NOT share a phase structure. They split into two pairs on an axis the legibility_scan grouping cannot see: {find, context} are query handlers (resolve scope -> build filter -> execute -> assemble), while {get, update} are single-artifact handlers (reject a removed param off the raw args -> parse -> id to row -> conditional-key response assembly). The read-overlay (shadow_main_pairs) is shared by get and find ONLY; update uses a different worktree operation (resolve_write_target, fork-on-first-write) and context has none at all -- so \"apply overlay\" is not a shared phase, it is 2 of 4. The one thing genuinely common to all four is not a phase but a convention: repair-and-continue, where a handler fixes or notices something and rides the notice back in the response (both update.rs and find.rs emit a \"corrections\" key from two entirely unrelated mechanisms). No extraction should be driven from this grouping. Following the instruction DID surface real duplication, on a different axis and including a file legibility_scan never grouped here -- recorded as SD-10, with its behavioural consequence filed as docs/issues/2026-08-15-context-scope-all-crosses-umbrella-boundary.md.","notes":"Instrument caveat, load-bearing: all four report an IDENTICAL cost tuple (22 truncations / 1 edit_fail / 6 sessions) for four distinct symbols in four distinct files. Identical costs across distinct symbols means attribution is coarser than per-symbol — the GROUP is evidence, the ranking within it is not. Do not pick a target by that ordering. Rows owned by docs/trackers/legibility-backlog.md (cd886c414f6751b4), which is itself stale (last written ~2026-05-09); a write=true scan refreshes it.","sites":["src/librarian/tools/get.rs::call (482 lines)","src/librarian/tools/context.rs::call (379 lines)","src/librarian/tools/find.rs::call (327 lines)","src/librarian/tools/update.rs::call (272 lines)"],"title":"The four librarian ::call handlers are the measured friction"}
```

### SD-4 — The catalog boundary is a suggestion — tool handlers issue raw SQL

**Kind:** boundary-leak · **Severity:** low · **Status:** blocked-on-decision

12 files under `src/librarian/tools/` use `rusqlite` directly while `src/librarian/catalog/` ships 15+ modules for exactly that purpose. `get.rs` imports five catalog modules (`artifact`, `augmentation`, `entry_cite`, `links`, `observations`) AND raw `rusqlite`, then issues three ad-hoc queries. Partly defensible: `doctor.rs` holds 22 of the hits and IS the catalog drift scanner, so raw SQL is its subject matter. `get.rs` / `context.rs` / `event_create.rs` / `graph.rs` are ordinary read handlers with no such excuse.

**Do NOT start.** This is a boundary question, not a refactor — it needs an architecture decision about which queries belong behind `catalog/` before any code moves.

```params-entry
{"evidence":"12 files under src/librarian/tools/ use rusqlite directly while src/librarian/catalog/ ships 15+ modules for exactly that purpose. get.rs imports five catalog modules (artifact, augmentation, entry_cite, links, observations) AND raw rusqlite, then issues three ad-hoc queries. Partly defensible: doctor.rs holds 22 of the hits and IS the catalog drift scanner, so raw SQL is its subject matter. get.rs / context.rs / event_create.rs / graph.rs are ordinary read handlers with no such excuse.","fix":"Do NOT start. This is a boundary question, not a refactor — it needs an architecture decision about which queries belong behind catalog/ before any code moves. Route to architecture review first.","notes":"Flagged, not proposed. Drawing this wall is architecture ground, not refactoring ground.","sites":["src/librarian/tools/get.rs:188","src/librarian/tools/get.rs:224","src/librarian/tools/get.rs:253","src/librarian/tools/context.rs:275","src/librarian/tools/event_create.rs:244","src/librarian/tools/graph.rs:118","src/librarian/tools/merge_worktree.rs:77","src/librarian/tools/state_at.rs:40","src/librarian/tools/worktree.rs:186","src/librarian/tools/temp_write_guard.rs:28","src/librarian/tools/workspace_state_at.rs:2","src/librarian/tools/doctor.rs (22 hits)"]}
```

### SD-5 — The `catalog-sql-hazards` memory describes shipped work as a pending plan

**Kind:** stale-surface · **Severity:** med · **Status:** fixed · **Closed by:** `experiments:121a2263`

The memory carried a "(plan: extract `escape_like_pattern` + a grep `#[test]` …)" note for work that had already shipped — helper and gate both live. Stale a SECOND way that would have misled anyone who checked: it named `src/librarian/filter.rs:230-236` as the "canonical Rust-side idiom" and quoted the triple-replace inline, but that line is now a CALL to the helper and contains no `.replace` at all. The memory pointed at a call site and described it as the definition. Rewritten into two halves — Rust settled, SQL side routed to SD-2. Severity was on leverage rather than blast radius: memories are the first surface every agent reads and are advertised by name at session start, so a stale one actively routes work toward something already done.

```params-entry
{"closed_by":"experiments:121a2263, not-yet-on-master","evidence":"The memory read: 'The idiom is duplicated in ~5 inline sites with no shared helper -> [bug file] (plan: extract escape_like_pattern + a grep #[test] asserting every LIKE literal pairs with ESCAPE)'. Both shipped — helper at src/librarian/util.rs with 5 tests, gate beside it. Stale a SECOND way that would have misled anyone who checked: it named src/librarian/filter.rs:230-236 as the 'canonical Rust-side idiom' and quoted the triple-replace inline, but that code no longer contains a .replace at all — line 230 is now a CALL to the helper. The memory pointed at a call site and described it as the definition.","fix":"DONE. Rewritten into two halves: Rust side settled (call the helper, live callers named, bug file closed); SQL side still open (second implementation, 4 sites, no guard) and routed to SD-2.","notes":"Severity was on leverage, not blast radius: memories are the first surface every agent reads and are advertised by name at session start, so a stale one actively routes work toward something already done.","sites":[".codescout/memories/catalog-sql-hazards.md"],"title":"The catalog-sql-hazards memory describes shipped work as a pending plan"}
```

### SD-6 — Archiving a bug file makes its memory anchor report `Deleted`, not moved

**Kind:** coverage-gap · **Severity:** med · **Status:** fixed · **Closed by:** `experiments:04891bd3`

3 of 3 memory-anchor sidecars referencing a bug file pointed at the pre-archive path — 100%. `check_path_staleness` (`src/memory/anchors.rs:145`) branches on `!full.exists()` FIRST and pushes `AnchorStatus::Deleted`; only an existing file reaches the hash comparison that can yield `Changed`. So an archived bug file reports as DELETED, which is strictly false and strictly worse than `Changed`: `Changed` says "re-read this", `Deleted` says "the thing this memory was built on is gone". Content survives `git mv` byte-for-byte — proven by `claude-code-mcp-env`'s recorded hash matching `sha256sum` of the archived file exactly. Hash handling deliberately differs per sidecar, and one was left MISMATCHED on purpose: that content did change and nobody has reconciled the memory, so the mismatch is a true warning that must not be silenced to make a checklist green. Extends SD-1 to a machine-readable surface, and is the sharper half — prose drift reads wrong, this degrades a detector.

```params-entry
{"closed_by":"experiments:04891bd3, not-yet-on-master","evidence":"3 of 3 memory anchor sidecars referencing a bug file pointed at the pre-archive path — 100%. check_path_staleness branches on !full.exists() FIRST and pushes AnchorStatus::Deleted; only an existing file reaches the hash comparison that can yield Changed. So an archived bug file is reported as DELETED, which is strictly false and strictly worse than Changed: Changed says 're-read this', Deleted says 'the thing this memory was built on is gone'. Content survives git mv, proven byte-for-byte — claude-code-mcp-env's recorded hash d54a729e...a648 matched sha256sum of the archived file exactly, so its repair was path-only with no hash edit.","fix":"All three paths repointed at docs/issues/archive/. Hash handling deliberately differs: claude-code-mcp-env path-only (hash already correct); catalog-sql-hazards path + re-stamped hash, justified because this session verified the memory against the file's current state (121a2263), plus a new anchor for src/librarian/util.rs; kotlin-lsp-rogue-investigation path-only with the hash left MISMATCHED on purpose — that content did change and nobody has reconciled the memory, so the mismatch is a true warning that must not be silenced to make a checklist green.","notes":"Extends SD-1 to a machine-readable surface, and is the sharper half: prose drift reads wrong, but this degrades a detector. Verified mechanically — all 9 anchors across the 3 sidecars now resolve (3 did not before), sha256sum -c reports 3 OK / 6 FAILED. The 6 are genuine content drift on files that exist: signal, not defect, and exactly the worklist for a future memory-reconciliation pass.","sites":[".codescout/memories/catalog-sql-hazards.anchors.toml",".codescout/memories/claude-code-mcp-env.anchors.toml",".codescout/memories/kotlin-lsp-rogue-investigation.anchors.toml","src/memory/anchors.rs:145 (check_path_staleness)"],"title":"Archiving a bug file makes its memory anchor report Deleted, not moved"}
```

### SD-7 — The tracker archetype can append an entry atomically but cannot update one

**Kind:** boundary-leak · **Severity:** low · **Status:** open

`artifact` dispatched `append_entry` and nothing else at entry grain, while `apply_merge_patch` replaces arrays wholesale — so flipping one row's status required re-sending the ENTIRE `items` array. Hit live while flipping SD-5 to `fixed` in this very tracker, and paid a third time closing SD-8, which required reconstructing SD-8's own row first because a naive rewrite would have deleted the row being closed. The asymmetry matters because status flipping IS the point of a status tracker: the operation the archetype performs most often is the one it does least safely. The shrink guard cannot catch it — a write that grows the file passes by construction.

**Verify-open note (2026-08-18):** `artifact(action="update_entry", …)` now exists and merges named fields onto a single entry, refusing an unknown `entry_id` with the list of ids that do exist. Re-check this entry against the current dispatch before treating it as open — it looks like a zombie-open, but the reading has not been done.

```params-entry
{"evidence":"artifact dispatches append_entry and nothing else at entry grain — grepping the action match arms for update_entry / patch_entry / entry_patch returns only 'append_entry' => .... apply_merge_patch replaces arrays wholesale, so flipping one row's status requires re-sending the ENTIRE items array. Hit live while flipping SD-5 to fixed in this very tracker.","fix":"An entry-grain update (match by id, patch named fields) mirroring append_entry's atomicity. Feature, not refactor — route through design first.","notes":"The asymmetry matters because status flipping IS the point of a status tracker: the operation the archetype performs most often is the one it does least safely. The librarian guide already names this failure mode for body sections ('reconstructing a section from memory to append one entry silently drops any child you forgot') and the shrink guard cannot catch it, because a write that grows the file passes by construction. Same hazard, params side. PAID A THIRD TIME on 2026-08-15: closing SD-8 required reconstructing SD-8 itself into the local params file first, because it had been appended rather than written there — a naive rewrite would have deleted the row being closed.","sites":["src/librarian/tools/artifact.rs:203","src/librarian/tools/append_entry.rs"]}
```

### SD-8 — Three source citations point at bug files that exist nowhere

**Kind:** stale-surface · **Severity:** low · **Status:** fixed · **Closed by:** `experiments:c692f901`

Split out of SD-1 when its sweep landed: of 111 unique cited bug files, 95 had merely moved and were repointed mechanically, 10 were live, and these 3 resolved to nothing in either location. Git history answered all three. `2026-07-13-semantic-search-misleading-stack-error-on-missing-env.md` was NEVER CREATED — `git log --diff-filter=A` across all refs returns nothing. `2026-03-24-kotlin-lsp-concurrent-instances.md` existed and was pruned as a duplicate in `c6184884`, exactly as CLAUDE.md records. The third was never a path at all: prose shorthand with a literal ellipsis. The never-created citation is DROPPED rather than replaced — both sites already carry prose giving the full reason, so the citation was ornament, and inventing a plausible substitute is what `dont-fabricate-commit-rationale` warns against. Verified by the gate rather than by eye, which is the point of having built it.

```params-entry
{"closed_by":"experiments:c692f901, not-yet-on-master","evidence":"Split out of SD-1 when its sweep landed: of 111 unique bug files cited from Rust source, 95 had merely moved to archive/ and were repointed mechanically, 10 are live, and these 3 resolved to nothing in either location. Git history answered all three. 2026-07-13-semantic-search-misleading-stack-error-on-missing-env.md was NEVER CREATED — `git log --diff-filter=A` across all refs returns nothing. 2026-03-24-kotlin-lsp-concurrent-instances.md existed and was pruned as a duplicate in c6184884, exactly as CLAUDE.md records. The third was never a path at all: prose shorthand with a literal ellipsis.","fix":"DONE — experiments:c692f901. The never-created citation is DROPPED rather than replaced: both sites already carry prose giving the full reason, so the citation was ornament, and inventing a plausible substitute is what dont-fabricate-commit-rationale warns against. The pruned one now cites the `gotchas` memory (canonical per CLAUDE.md) and names the pruning commit so the next reader does not go hunting. The elided one is written out to its archive path.","notes":"Verified by the gate rather than by eye, which is the point of having built it: scanning the three files, both surviving citations report verdict=resolved and CLAUDE.md resolves at fs/mod.rs:315 where the dead path used to sit. The other 3 in the original bucket are fabricated test fixtures (2026-01-01-x.md, 2026-01-01-y.md, 2026-08-07-example.md) and are correct as they are.","sites":["src/tools/semantic/semantic_search.rs:52 and :997","src/embed/preflight.rs:265","src/fs/mod.rs:313"]}
```

### SD-9 — Two named false-positive classes on the new code-comment surface

**Kind:** coverage-gap · **Severity:** low · **Status:** open

Surfaced while verifying SD-8; both reported broken at med and neither is drift. (1) **Historical provenance** — `//! Moved from src/tools/symbol/path_helpers.rs (Phase 6.2)`. The path is absent BECAUSE the move happened, so the sentence is true and the citation unresolvable by design — exactly the family `cap_released_history` already exists for. (2) **Fixture filenames in test comments** — comments naming files the test creates in a tempdir (`ignored_big.rs`, `keep.rs`, `only_in_a.rs`, `node_modules/skip.js`); they never existed in the repo and never will. Neither class gates: both land at med behind `cap_code_comment`. A provenance cap would need prose-pattern matching on "moved from" / "renamed from", which is fragile; a fixture cap would need to know a path is created at runtime, which the scanner cannot see. These are the PRICE of the code-comment surface, not defects in it — recorded so a future session weighing "is this gate noisy?" has the numerator and the denominator instead of an impression.

```params-entry
{"evidence":"Surfaced while verifying SD-8, both reported broken at med and neither is drift. (1) HISTORICAL PROVENANCE — `//! Moved from src/tools/symbol/path_helpers.rs (Phase 6.2)`. The path is absent BECAUSE the move happened, so the sentence is true and the citation unresolvable by design. Exactly the family cap_released_history already exists for: a statement correct at its moment that must not be 'corrected' into falsehood. (2) FIXTURE FILENAMES IN TEST COMMENTS — comments describing a scenario name files the test creates in a tempdir (`ignored_big.rs`, `keep.rs`, `only_in_a.rs`, `node_modules/skip.js`). They never existed in the repo and never will.","fix":"Not obviously worth fixing, and recorded to stop the next reader re-deriving it. Neither class gates: both land at med behind cap_code_comment. A provenance cap would need to recognise phrasing ('moved from', 'renamed from', 'was'), which is prose-pattern matching and fragile. A fixture cap would need to know a path is created at runtime, which the scanner cannot see. The honest options are to leave them, or to teach authors the existing `audit-doc-refs:ignore` marker — a decision about convention rather than code.","notes":"Worth stating plainly: these are the PRICE of the code-comment surface, not defects in it. The surface found 95 real stale citations and a genuinely dead reference; the residual is a handful of unresolvable-by-design mentions at non-gating severity. Recorded so a future session weighing 'is this gate noisy?' has the numerator and the denominator instead of an impression.","sites":["src/fs/mod.rs:3 (historical provenance)","src/embed/preflight.rs:368, :421, :439 (fixture filenames)","src/fs/mod.rs:467 (fixture filename)"]}
```

### SD-10 — The scope-resolution prologue is written three times; two are verbatim twins, the third is an undeclared choice

**Kind:** law-leak · **Severity:** med · **Status:** fixed · **Closed by:** `experiments:649dc0a4`

`find.rs:524` and `workspace_state_at.rs:98` opened with the same ~30-line block, verbatim down to the line-wrap position of the shared error string; `context.rs:56` carried only the first and last of its four steps. Because `apply_scope` maps `Scope::All` to no clause at all (`src/librarian/tools/scope.rs:75`), `context` ran UNFILTERED where the other two narrowed to umbrella member prefixes. MEASURED against the live server, not inferred from source: `artifact(find, scope=all)` reported `scope.applied=umbrella` while `librarian(context, scope=all)` reported `all` and returned an artifact belonging to a project outside the umbrella. Sharper still, `find`'s own overflow hint recommends `scope=all`, so the narrower meaning is what an agent learns and the wider one is what `context` delivers.

The fix shape mattered: restoring the "missing" steps in `context.rs` would have BROKEN intended behaviour, so `resolve_scope(requested, current, policy)` declares the difference (`UmbrellaPolicy::Require` at `find` and `workspace_state_at`, `::Literal` at `context`) rather than erasing it. Three lessons worth keeping. (1) Instrument axis: `legibility_scan` ranks by per-symbol cost, so it can only see a law duplicated WITHIN one symbol — `workspace_state_at.rs` held one of the three copies and was never in the group. (2) Structural and behavioural findings have independent lifetimes: the behavioural half closed `wontfix` as intended while the duplication survived untouched, because it was measured as two verbatim copies rather than inferred from the symptom. (3) Test-shape followed the ruling, not the symptom — the planned parity test became WRONG once the divergence was blessed, so what shipped is a parity sweep asserting agreement on every input EXCEPT an explicit `all`, plus a discriminating-pair test. Both guards mutation-verified.

```params-entry
{"closed_by":"experiments:649dc0a4","evidence":"find.rs:524 and workspace_state_at.rs:98 open with the same ~30-line block, verbatim down to the line-wrap position of the shared error string (find.rs:529, workspace_state_at.rs:103): default the scope, reject scope=all when the project has no umbrella, alias All->Umbrella when it has one, fall back to All when there is no current project. context.rs:56 carries only the first and last of those four steps. Because apply_scope maps Scope::All to no clause at all (src/librarian/tools/scope.rs:75), context runs UNFILTERED where the other two narrow to umbrella member prefixes. MEASURED 2026-08-15 against the live server, not inferred from source: artifact(find, scope=all) reported scope.applied=umbrella; librarian(context, scope=all) reported all and returned an artifact belonging to a project outside the umbrella. Sharper still, find's own overflow hint recommends scope=all (hints.expand), so the narrower meaning is what an agent learns and the wider one is what context delivers.","fix":"DONE — experiments:649dc0a4, not-yet-on-master. Extracted resolve_scope(requested, current, policy) beside apply_scope in src/librarian/tools/scope.rs, with UmbrellaPolicy::Require at find.rs and workspace_state_at.rs and UmbrellaPolicy::Literal at context.rs. The fix shape mattered: restoring the \"missing\" steps in context.rs would have BROKEN intended behaviour, so the extraction declares the difference rather than erasing it. Semantics preserved exactly, including the subtlety that the umbrella GUARD keys off the raw Option (a.scope == Some(All)) while the ALIAS keys off the defaulted value -- equivalent today since the default is Repo, and preserved regardless in case that default moves. Structural delta measured: the fallback arm went 3 occurrences -> 1. Gate 3850 passed / 0 failed / 50 ignored against a 3842 baseline taken before the first edit; +8 is exactly the tests added, so no pre-existing test changed behaviour.","notes":"Supersedes SD-3, whose hypothesis was falsified by the reading it mandated. Three lessons worth keeping. (1) Instrument axis: legibility_scan ranks by body size and per-symbol cost, so it can only see a law duplicated WITHIN one symbol -- workspace_state_at.rs held one of the three copies and was never in the group. (2) Structural vs behavioural findings have independent lifetimes: the behavioural half was closed wontfix (intended) while the duplication half survived untouched, because it was measured as two verbatim copies rather than inferred from the symptom. (3) Test-shape followed the ruling, not the symptom. The planned parity test (\"the three handlers must resolve a triple identically\") became WRONG once the divergence was blessed -- they are now REQUIRED to differ on one input. What shipped instead is a parity sweep asserting they agree on every input EXCEPT an explicit all, plus a discriminating-pair test. Both new guards are mutation-verified rather than merely green: re-inlining the arm in context.rs made the DRY gate fail and name the file, and flipping context to Require made the e2e test fail on the aliasing assertion. Coverage note: the Require side needed no new characterization test because find already had scope_all_blocked_without_umbrella and scope_all_allowed_with_umbrella; the Literal side had ZERO coverage, which is exactly why it read as an accident.","sites":["src/librarian/tools/find.rs:524 (full prologue)","src/librarian/tools/workspace_state_at.rs:98 (full prologue, verbatim)","src/librarian/tools/context.rs:56 (truncated -- steps 2 and 3 absent)"]}
```

### SD-11 — Augmented-tracker params are a citation surface the doc-ref gate cannot see

**Kind:** coverage-gap · **Severity:** med · **Status:** open

Measured while recording SD-10. Its params fields carry roughly ten `path:line` citations (`find.rs:524`, `workspace_state_at.rs:98`, `context.rs:56`, `scope.rs:75`, …); a grep of the on-disk file for `SD-10` returned 2 hits, BOTH from hand-written history prose and none from params. Augmented params live in the catalog `augmentation` table, not in the markdown file, and `render_template` output is produced at read time rather than written to disk — so every citation stored in params is outside `audit_doc_refs`' reach. Recorded, not fixed: no evidence yet of an actual rotted params citation, and none of the three candidate shapes is obviously cheap — (a) teach `audit_doc_refs` to read augmentation params from the catalog, which puts a DB dependency into a filesystem linter; (b) render params to disk on write, which changes the augmented-artifact contract and the body-shrink guard's arithmetic; (c) require params citations be duplicated into the prose body, a co-change contract enforced by convention — exactly the failure mode SD-2 was opened to remove. Directly bounds the value of SD-1: that work extended the gate from markdown prose to code comments, and this is the third surface — the one the project's most-cited trackers use. Only AUGMENTED trackers are affected; `bug-fix-session-log.md` and `reconnaissance-patterns.md` are plain markdown and fully scanned.

**Note (2026-08-18):** this backfill is a partial, deliberate instance of option (c) — each entry's disposition and load-bearing measurement now reach git, while the full `evidence` / `fix` / `notes` bodies still do not. See also [[2026-11-26-bl-29-append-entry-writes-catalog-only-state-so-the:BL-29]].

```params-entry
{"evidence":"Measured 2026-08-15 while recording SD-10. Its params fields carry roughly ten path:line citations (src/librarian/tools/find.rs:524, workspace_state_at.rs:98, context.rs:56, scope.rs:75, ...). grep of the on-disk docs/trackers/structural-debt-refactor.md for SD-10 returns 2 hits, BOTH from the hand-written history prose -- none from params. Augmented params live in the catalog augmentation table, not in the markdown file, and render_template output is produced at read time (librarian context) rather than written to disk. audit_doc_refs scans files on disk, so every citation stored in params is outside its reach.","fix":"RECORDED, NOT FIXED -- no evidence yet of an actual rotted params citation, and the fix is not obviously cheap. Three candidate shapes, none costed: (a) teach audit_doc_refs to read augmentation params from the catalog for artifacts it already scans, which puts a DB dependency into a filesystem linter; (b) render params to disk on write so the existing scanner sees them, which changes the augmented-artifact contract and the body-shrink guard's arithmetic; (c) accept the gap and require params citations be duplicated into the prose body, which is a co-change contract enforced by convention -- exactly the failure mode SD-2 was opened to remove. Revisit when a params citation is observed stale.","notes":"Directly bounds the value of SD-1/SD-1b. That work extended the gate from markdown prose to code comments and swept 95 stale citations; this is the third surface, and it is the one the project's own most-cited trackers use. Scope note: only AUGMENTED trackers are affected -- docs/trackers/bug-fix-session-log.md and docs/trackers/reconnaissance-patterns.md are plain markdown (verified not-augmented this session) and are fully scanned.","sites":["docs/trackers/structural-debt-refactor.md (params.items[].evidence/fix/notes)","docs/trackers/tool-usage-patterns.md (params.observations[])","any augmented tracker whose params carry path:line citations"]}
```

## History

### 2026-08-15 — stream opened

Survey run on `1911af3d` after the backlog drive closed 14 of 15 bugs. Five
findings recorded (SD-1..SD-5). No code touched — the survey was read-only, and
the merge to `master` (a clean fast-forward, 0/690) is on the user's hold.

### 2026-08-15 — SD-5 and SD-6 closed; SD-6 and SD-7 discovered while working

SD-5 fixed in `experiments:121a2263` (not-yet-on-master). The memory was stale
twice over: it described the `escape_like_pattern` extraction as an owed plan,
and it named `src/librarian/filter.rs` line 230 as the canonical inline idiom
when that line is now a *call* to the helper. Rewritten into a settled Rust half
and an open SQL half, the latter routed to SD-2.

**SD-6 was found by pulling on SD-5's thread**, and is the sharper half of
SD-1. Every memory anchor sidecar citing a bug file pointed at the pre-archive
path — 3 of 3. Because `check_path_staleness` (`src/memory/anchors.rs`) tests
`!full.exists()` *before* comparing hashes, an archived bug file is reported as
`Deleted` rather than `Changed`: a strictly false verdict, and the more damaging
one, since `Changed` says "re-read this" while `Deleted` says "the thing this
memory rests on is gone." Fixed in `experiments:04891bd3` (not-yet-on-master).
Content survives `git mv` — proven byte-for-byte, as one anchor's recorded hash
matched the archived file exactly — so two repairs were path-only. The third
hash was left deliberately mismatched: that file's content really did change and
nobody has reconciled the memory, so the mismatch is a true warning, and
silencing it to make a checklist green would have been the wrong trade.

**SD-7 was found by trying to close SD-5 in this tracker.** Flipping one row's
status requires re-sending the entire `items` array, because `artifact`
dispatches `append_entry` and nothing else at entry grain. The operation a
status tracker performs most often is the one it does least safely. Worked
around here via `params_path` plus a post-write verification that all seven ids
survived; recorded rather than fixed, because an entry-grain update is a feature.

Baseline re-run after both fixes: **3818 passed / 0 failed / 50 ignored** —
unchanged, as a behaviour-preserving change requires.

### 2026-08-15 — SD-1a swept; SD-1's own measurement was wrong by an order of magnitude

`experiments:53796432` (not-yet-on-master) repointed **95** archived bug-file
citations across 86 `.rs` files. SD-1 had recorded "7 distinct stale paths, 12
occurrences." The true figure: **111 unique bug files cited across 94 files — 10
live, 95 archived-and-stale, 6 nonexistent. 86% stale.**

The method is the lesson, and it failed twice in one sitting, both times
silently:

1. The 7/12 figure came from running `audit_doc_refs` over
   `--paths 'src/**/*.rs'` — a markdown parser pointed at Rust. It reads
   `tokio::sync::Semaphore` as a link and reports 33,105 refs, so the handful of
   `docs/`-shaped findings that surface are an arbitrary fraction, not a count.
   **A tool used outside its domain does not fail loudly; it answers.**
2. The follow-up sweep nearly repeated it. A default-mode `grep` reported "50
   matches in 20 files" with a footer reading "Showing 50 of 50"; `mode="files"`
   on the identical pattern reported **266 in 94**. Building the substitution
   list from the first would have swept a fifth of the sites and reported done.

Both are the shape [[bug-fix-session-log:W-39]] already tabulated — a count asserted from a method that
cannot produce it. The correction here is not a bigger number but a different
instrument: enumerate, classify against the filesystem, then re-classify
afterwards and require the residual to be zero.

Verification, because a 236-line substitution deserves it: the diff is
**symmetric** (236 insertions, 236 deletions across 86 files — a pure path
substitution cannot add or remove a line); post-sweep classification reads
`live=10 stale=0 gone=6`; a grep for a doubled archive segment returns zero; baseline
**3818 / 0 / 50** unchanged, `fmt --check` and `clippy --all-targets -D warnings`
clean.

SD-1 stays **open** on purpose. The sweep fixes today's state; only the gate
(SD-1b) stops the next archive wave from re-opening it, and that is a feature
needing a design pass rather than a sweep.

### 2026-08-15 — SD-2 closed: one spelling, and a gate that proved itself twice

`experiments:31609aa5` (not-yet-on-master). Nested-`REPLACE` occurrences across
`src` went **5 → 1**.

Two things the survey had wrong, both discovered by doing the work:

**The duplicated unit was larger than recorded.** The `|| '/%' ESCAPE` tail is
shared as well, so what sat at four sites was the whole *strict-descendant
predicate*, not merely the escape idiom. Extracting the larger concept removed
more duplication and — the actual test for whether an extraction is real — gave
the function an obvious name.

**The operand asymmetry is the reason the second implementation exists at all.**
`catalog::worktree::covering_conn` escapes a per-row **column**; the other three
escape a bound parameter. A column cannot be reached by `escape_like_pattern`,
which acts on a Rust-side value. Three separate comments each explained this
independently — the surest sign a shared concept was going unnamed.

Behaviour preservation is proven rather than argued:
`descendant_path_like_reproduces_the_pre_extraction_sql_exactly` pins the exact
pre-refactor string, whitespace included, and passed first try. A stray line
continuation in the helper's `format!` would change the query text even though
SQL tolerates it; that assertion is what would catch it. Three property tests
cover what a snapshot cannot explain — escape order, strict-descendant
anchoring, operand interpolation.

**The guard is the deliverable, not the tidiness.** The Rust-side gate could not
do this job: it greps a Rust call signature, and this idiom is SQL text. One law
with two spellings needs two gates, or the unguarded spelling is the one that
drifts. It was mutation-verified twice — once deliberately, and once by
accident, catching my own characterization test's expected literal as a genuine
second occurrence in the same commit that introduced it.

One process note for the next session, because it recurred today:
`cargo test --lib descendant_path_like` reported **4/4 green while the suite was
broken**, because the filter matches the behaviour tests but not
`sql_descendant_like_...`. That is F-48 — a name filter selects by naming
convention, not by blast radius. Only `--workspace` tells the truth.

Baseline: **3823 / 0 / 50** (from 3818, +5 tests), `fmt --check` and
`clippy --all-targets -D warnings` clean.

### 2026-08-15 — SD-1 closed: the gate can now see citations in code

`experiments:450880c7` (not-yet-on-master). The scan went **947 → 1390 files**,
**50,206 → 51,310 refs**, exit 0.

**The abstraction was not built, because it already existed.** `get_ts_language`
is documented in-tree as the single source of truth for tree-sitter language
resolution, shared by the AST parser and the embedding chunker — this is its
**third** consumer. A trait with one impl per language would have been a fourth
language mapping to keep in sync, which is the one-implementor bureaucracy
`tool-registration-rule-of-three` exists to prevent. There is therefore **no
per-language code**: one predicate, `kind().contains("comment")`, covers all
nine grammars.

That predicate was the load-bearing unknown — confirmed from working code for
only five of nine. `every_supported_language_yields_its_doc_text` now proves it
for all ten language keys and fails loudly if a grammar upgrade renames a node.
That guard earns its keep because **a scanner that finds nothing is
indistinguishable from a codebase with nothing to find.**

**Python needed a second shape and would otherwise have been silently
half-covered.** It documents in *string literals* — a docstring is
`expression_statement > string`, carrying no comment node — so a comment-only
extractor returns its `#` notes and drops every docstring. One explicit,
language-gated special case, guarded from both sides: docstrings extracted;
assigned and non-leading strings NOT treated as documentation; and the rule
proven not to leak into TypeScript, where a leading bare string is a directive.

Two integration notes worth keeping. The discriminator is *"has a grammar"*,
not *"is a source file"* — `detect_language` answers `Some("markdown")` for
`.md`, so the obvious test would have routed every markdown file into the
comment extractor and found nothing anywhere. And dispatching inside the
existing loop incidentally fixed the `--paths 'src/**/*.rs'` footgun that
produced 33,105 bogus refs earlier today; restricting to documentation nodes
is a measured **~30×** noise reduction (443 source files → 1,104 refs, against
33,105 from 275 files parsed whole).

**The cap is tested rather than assumed, and the reason is the lesson.** The
first live scan produced **zero** `code_comment_capped` findings — good news
about the corpus, and no evidence at all that the cap works. Exit 0 there means
nothing needed capping, not that capping happens. So the policy moved into a
pure function beside `cap_released_history` and is pinned by a discriminating
pair: a no-op fails the High→Med assertion, a blanket always-Med fails the
reasons-survive assertion.

The three citations that resolve to nothing are split out as **SD-8** — no rule
can fix them, so they were deliberately left out of the sweep.

Baseline: **3835 / 0 / 50** (from 3818, +17 tests), fmt and clippy clean.

### 2026-08-15 — correction: SD-1b saw a fifth of what it was built for, and my "cap never fired" claim was wrong

Two errors from the same root, both mine, both worth keeping because the shape
recurred three times in one session.

**The cap claim was false.** The entry above said the first live scan produced
zero `code_comment_capped` findings, and reasoned from that to "the cap is
untested." It fires. I had run that scan as `… | head -8`, so the buffer held
**eight lines**, and I grepped those and read the empty result as a fact about a
1390-file corpus. A second attempt failed the same way for a different reason:
run bare, the findings array itself reports `"shown": 50, "total": 51833` — a
0.1% sample. Production evidence exists and is narrow and sufficient:
`src/fs/mod.rs` returns three findings, two carrying
`severity_reason=code_comment_capped`.

That is the third instance today of **measuring the instrument and reporting it
as the subject** — after the markdown auditor pointed at Rust, and the
default-mode grep capped at 50 while its footer read "Showing 50 of 50". The
parallel session filed the grep one as its own bug file. The tests written on
the false premise are still correct and stay: a policy deserves a test whatever
prompted it.

**SD-1b covered 20% of its target.** `parse_refs` extracts from exactly three
places — inline code spans, fenced blocks, link targets — and of 699
`docs/*.md` citations in this repo's `.rs` files only **140** are backticked.
Fixed in `experiments:63b279ed` with a prose branch that only the source-comment
path calls, leaving markdown byte-identical.

The first working version of that was not shippable, which is the part worth
remembering. Prose carries no backticks to signal "this is a path", so
`classify` admits any slash-bearing word: one file went **2 → 106 refs**, 97 of
them junk — the comment markers `//` and `///` themselves, plus slash-joined
English like `overview` / `read` and `generated` / `vendored` (written apart
here on purpose: quoted as one token they trip the markdown scanner, which has
no extension guard — writing about a false positive produced two).
Stripping the marker and requiring a file extension
brings it to **3 refs, 0 unknowns**. The extension rule is deliberately strict
and misses citations written without one; that is a malformed citation, better
fixed in the comment than accommodated by a fuzzier matcher.

**The noise came from where I wasn't looking.** Unknown verdicts went
24,932 → 25,333 with the code-span branch (**+401**) and → 25,349 with prose
(**+16**). The branch I was scrutinising contributed 4%; the one already shipped
contributed 96% — backticked table-dot-column refs (`commits` `git_root`,
`artifact` `slug`) that the prose guard rejects but never reaches. Proportionate
on a 25k base, non-gating, left alone deliberately.

Repo-wide: **51,833 refs, 16,398 resolved, exit 0.** Baseline **3842 / 0 / 50**
(from 3818, +24 tests).

### 2026-08-15 — SD-8 closed by git history; SD-9 names what the new surface costs

`experiments:c692f901`. The three citations left out of the sweep on purpose —
no rule could fix them — each turned out to have a different answer, and
**`git log` supplied all three**.

The most interesting was the semantic-search misleading-stack-error slug (named
without its extension here on purpose — spelled in full it is itself an
unresolvable citation, which is the third time in this stream that writing
*about* drift has produced drift). It was cited twice, and
`git log --diff-filter=A` across all refs returns **nothing**. The file was
never created. Both sites already carried prose giving the full reason, so
the citation was ornament and is dropped rather than replaced — inventing a
plausible substitute is precisely what `dont-fabricate-commit-rationale` warns
against. The second was pruned as a duplicate in `c6184884` and now cites the
`gotchas` memory that CLAUDE.md already makes canonical, naming the pruning
commit so the next reader does not go hunting. The third was never a path:
prose shorthand with a literal ellipsis.

Verified by the gate rather than by eye, which is the point of having built it —
both surviving citations report `verdict=resolved`, and `CLAUDE.md` resolves at
`src/fs/mod.rs:315` where the dead path used to sit.

**SD-9 records the price of the code-comment surface**, so a future session
asking "is this gate noisy?" gets a numerator and a denominator instead of an
impression. Two false-positive classes, both non-gating: *historical
provenance* (`//! Moved from … (Phase 6.2)` — the path is absent BECAUSE the
move happened, so the sentence is true and unresolvable by design, the same
family `cap_released_history` already exists for) and *fixture filenames in
test comments* (files the test creates in a tempdir, which never existed in the
repo). Against that: the surface found 95 real stale citations and one
genuinely dead reference.

**SD-7 was paid a third time here**, and this instance would have caused real
loss rather than friction. Closing SD-8 meant rewriting the whole `items`
array — but SD-8 had been *appended*, so it was not in the local params file,
and a naive rewrite would have deleted the very row being closed. Reconstructed
it first, then rewrote, then appended SD-9. Post-write check confirms all nine
ids survived.

### 2026-08-15 — SD-3 discharged and falsified; the duplication it was looking for is real, elsewhere, and already broken

SD-3's own `fix` field carried an instruction rather than a proposal: *"UNVERIFIED whether the four share a phase structure. Read the other three BEFORE proposing any extraction."* All four bodies were read in full at `1d22b715`. The hypothesis is **falsified**, and following the instruction anyway produced a better finding than the hypothesis would have.

**The four do not share a phase structure.** They split into two pairs, on an axis the grouping that produced them cannot see:

- **Query handlers** — `src/librarian/tools/find.rs`, `src/librarian/tools/context.rs`. Resolve scope → build filter → execute → assemble.
- **Single-artifact handlers** — `src/librarian/tools/get.rs`, `src/librarian/tools/update.rs`. Reject a removed parameter off the raw `args` before deserializing → parse → id to row → assemble a response by conditional key.

The hypothesised "apply overlay" phase is 2 of 4, not 4 of 4: `get` and `find` share the read-overlay (`shadow_main_pairs`, and both say so in comments), `update` uses a different worktree operation entirely (`resolve_write_target`, fork-on-first-write), and `context` has none. What all four genuinely share is not a phase but a **convention** — repair-and-continue, where a handler fixes or notices something and rides the notice back in the response rather than erroring. `src/librarian/tools/update.rs` and `src/librarian/tools/find.rs` both emit a `corrections` key from two completely unrelated mechanisms. That is a convention worth naming, not a function worth extracting.

**What the reading found instead (SD-10).** The scope-resolution prologue is written three times. `src/librarian/tools/find.rs:524` and `src/librarian/tools/workspace_state_at.rs:98` carry the same ~30-line block verbatim — down to the line-wrap position of the shared error string. `src/librarian/tools/context.rs:56` carries a **truncated copy**: it keeps the no-current-project fallback and drops both the `scope="all"` umbrella guard and the `All → Umbrella` alias. Since `apply_scope` maps `Scope::All` to no clause at all (`src/librarian/tools/scope.rs:75`), `context` runs unfiltered where its two siblings narrow to umbrella members.

This was **measured, not inferred**. Both calls were run against the live server: `artifact(find, scope="all")` reported `scope.applied = "umbrella"`; `librarian(context, scope="all")` reported `"all"` and returned an artifact belonging to a project outside the umbrella. The duplicated error string names the exact harm its missing copy permits — *"without one it crosses into unrelated workspace projects"* — and `find`'s own overflow hint actively recommends `scope="all"`, so the narrower meaning is what an agent learns and the wider one is what `context` delivers. Filed as `docs/issues/archive/2026-08-15-context-scope-all-crosses-umbrella-boundary.md`.

**The instrument caveat repeats, one level up.** SD-3 already carried a warning that `legibility_scan` attributes cost too coarsely to rank *within* its group. The deeper limit is that it ranks by body size and per-symbol cost at all, so it can only ever see a law duplicated **within** one symbol. A law duplicated **across** symbols in different files is structurally invisible to it — which is why the highest-value structural finding here was invisible to the very ranking that opened the group, and why `src/librarian/tools/workspace_state_at.rs` (comfortably under the body budget, never flagged) turned out to hold one of the three copies.

SD-3 is marked `superseded`, closed by SD-10, rather than rewritten — a falsified premise that produced a good finding is worth keeping legible.

**And recording SD-10 surfaced SD-11.** Its params fields carry about ten
`path:line` citations, and none of them are in this file: a `grep` for `SD-10`
against the on-disk tracker returns only the two mentions in this prose. Params
live in the catalog's augmentation table, and `render_template` output is
produced at read time rather than written to disk — so `audit_doc_refs`, which
scans files, cannot see them. That is a third citation surface, after prose
(SD-1) and code comments (SD-1b), and it is the one the project's most heavily
cited trackers actually use. Recorded, not fixed: no params citation has been
observed stale yet, and all three candidate fixes have real costs — see SD-11.
**Partly superseded the same day — read the next entry before acting on this
one.** The heading's "already broken" was wrong: the owner confirms `context`'s
wider reach is intended. The duplication finding survives; the defect reading
does not.

The gap is bounded, though: only *augmented* trackers are affected.
`docs/trackers/bug-fix-session-log.md` and
`docs/trackers/reconnaissance-patterns.md` are plain markdown, verified
not-augmented this session, and are scanned in full.

### 2026-08-15 — the behaviour was intended; the structure was still duplicated

Owner decision on the question the previous entry raised:
`librarian(action="context")` **can and should** reach across everything when
asked for `scope="all"`. Broad, cross-project, cross-session visibility is the
point of an orientation tool — it should be able to look at other sessions'
state and whatever else orientation needs. The two handlers are not inconsistent
once read as different kinds of surface: `find` narrowing `all` to the umbrella
is a safety default for a *search* tool, and `context` taking `all` literally is
correct for an *orientation* one.

So `docs/issues/archive/2026-08-15-context-scope-all-crosses-umbrella-boundary.md` is
closed `wontfix`, its Hypothesis 2 moved from `deferred` to `confirmed`, and the
file kept rather than deleted — it was right about the mechanism and wrong about
what the mechanism meant, which is worth being able to read back.

**What survived the reversal, and why.** SD-10 lost none of its substance.
`src/librarian/tools/find.rs:524` and `src/librarian/tools/workspace_state_at.rs:98`
are still two verbatim copies of the same ~30-line block carrying the same
user-facing error string; edit the message in one and they diverge in silence.
That finding was measured *structurally* — two copies, one string — not inferred
from the behavioural symptom, and structural findings and behavioural ones have
independent lifetimes. A `wontfix` on the symptom is not a `wontfix` on the
structure. Worth stating plainly because the opposite mistake is the cheap one:
close the bug, close the row behind it, and lose the duplication that was real
all along.

**What the reversal did change is the fix shape.** Not "restore the missing
steps in `src/librarian/tools/context.rs`" but "make the difference
declarable". Extracting one prologue and handing `context` a trimmed variant
would re-encode the divergence as an omission a second time — the same shape
that produced this investigation. The extraction should instead take the
umbrella handling as an explicit parameter, `Require` for `find` and
`workspace_state_at`, `Literal` for `context`, so the choice is stated in the
signature at each call site. A comment rots; an absence says nothing; a named
policy argument cannot be misread as an accident. Severity drops `high` → `med`
accordingly: no user-visible defect remains, only a co-change hazard.

**And one finding is neither.** `apply_scope` deliberately over-selects in a
worktree session — both `Scope::Project` and `Scope::Repo` OR the worktree
prefix with the main prefix — and both arms carry the same comment saying
*"shadow-vs-main dedup happens post-query in find"*
(`src/librarian/tools/scope.rs:80`, `src/librarian/tools/scope.rs:91`).
`shadow_main_pairs` is called in `src/librarian/tools/find.rs` and
`src/librarian/tools/get.rs` only. `src/librarian/tools/context.rs` contains no
call to it and no occurrence of the string `worktree` at all;
`src/librarian/tools/workspace_state_at.rs` likewise. So a shared helper
documents an obligation that two of its callers never discharge, and one
artifact can be rendered twice into a budgeted bundle with nothing marking the
pair. That is orthogonal to scope width and outlived the decision unchanged:
`docs/issues/archive/2026-08-15-context-and-state-at-never-dedup-the-worktree-overlay.md`.
Inferred from the code, **not** measured — the bug file says so and carries the
reproduction that would settle it.

### 2026-08-15 — SD-10 closed: the divergence is now a parameter, not an absence

`experiments:649dc0a4`. `resolve_scope(requested, current, policy)` now sits
beside `apply_scope` in `src/librarian/tools/scope.rs`, called with
`UmbrellaPolicy::Require` from `src/librarian/tools/find.rs` and
`src/librarian/tools/workspace_state_at.rs`, and `UmbrellaPolicy::Literal` from
`src/librarian/tools/context.rs`. Structural delta measured: the fallback arm
went **3 occurrences → 1**, and a DRY gate holds it there.

**The fix shape was the whole question.** Restoring the "missing" steps in
`src/librarian/tools/context.rs` — the obvious reading of the original finding
— would have *broken
intended behaviour*. Extraction had to declare the difference rather than erase
it, which is why the policy is an argument rather than a comment.

**The planned test became wrong, and that is the lesson.** SD-10 originally
specified a parity test: one `(requested_scope, has_current_project,
has_umbrella)` triple must resolve identically in all three handlers. Once the
divergence was blessed, that test was not merely unnecessary — it asserted the
opposite of the truth. The handlers are now *required* to differ on exactly one
input. What shipped is a parity **sweep** asserting they agree on every input
*except* an explicit `all`, plus a discriminating-pair test where identical
inputs give opposite outcomes and the only difference is the policy named at the
call site. A test specified before a decision is a hypothesis about the
decision.

**Both new guards are mutation-verified, not merely green.** Re-inlining the arm
in `src/librarian/tools/context.rs` made the DRY gate fail *and name the
offending file*; flipping `context` to `Require` made the end-to-end test fail
on the aliasing assertion. A gate that cannot be made to fail is decoration.

**Coverage asymmetry, worth recording.** The `Require` side needed no new
characterisation test — `find` already had `scope_all_blocked_without_umbrella`
and `scope_all_allowed_with_umbrella`, and their passing untouched *is* the
behaviour-preservation proof. The `Literal` side had **zero** coverage. That
asymmetry is not incidental: a behaviour that exists only as the absence of a
block is a behaviour nothing can assert on, which is precisely why it was
reported as a defect rather than recognised as a choice.

Gate: **3850 passed / 0 failed / 50 ignored** against a 3842 baseline recorded
before the first edit — `+8` is exactly the count added, so no pre-existing test
changed behaviour. `cargo fmt --all` and
`clippy --workspace --all-targets -D warnings` both clean.

Still open and deliberately untouched: neither `src/librarian/tools/context.rs`
nor `src/librarian/tools/workspace_state_at.rs` dedups the worktree overlay that
`apply_scope` documents as the caller's job —
`docs/issues/archive/2026-08-15-context-and-state-at-never-dedup-the-worktree-overlay.md`.

### 2026-08-16 — the surface SD-1b built ran for the first time, and needed tuning

Not an SD item, recorded here because it closes SD-1b's loop and because the
first finding was about SD-1b itself.

**The gate had never executed.** SD-1b extended `audit_doc_refs` to scan code
comments, and every audit for the rest of that session went through a binary
predating it — 958 files scanned instead of 1,402, markdown only. The feature was
reported shipped and verified while never once running. On the first scan against
a current build it immediately found two stale citations in
`src/retrieval/config.rs` created **twenty minutes earlier**, by archiving a bug
file through the librarian and leaving the doc comments that cited its old path.
The fix-then-forget shape, committed by the session that spent the morning
building the thing that catches it. Recorded as [[reconnaissance-patterns:R-89]].

**Then the surface needed tuning, and the tuning nearly went wrong.** Measured on
Rust alone (`src/librarian/catalog/**`, 41 refs): **56% `unknown`**, essentially
all dotted identifiers naming SQL columns and struct fields. The obvious fix —
suppress dotted tokens — was recommended and would have been wrong. Every
non-Rust source file in the repo measured **5% unknown, 79% resolved**. The same
token is a Rust field *and* a Python module; suppressing it globally would have
deleted real references from five languages while improving the metric that
motivated the change, since those refs were already `unknown`. [[bug-fix-session-log:W-44]].

**Built instead** (`experiments:9b3e1e76`): `PathSyntax`, threaded from
`scan_code_comments` into the classifier — `ColonColonModules` for Rust,
`DottedModules` for the dotted-path languages and for markdown (deliberately
unchanged), `NoModules` for shell/CSS/HTML. Verified live on the rebuilt server:
`src/librarian/catalog/**` went 56% unknown → **0**, all non-Rust came back
**byte-identical**, and repo-wide Rust `resolved` went *up* (661 → 667) while
`unknown` fell 358 → 116. Zero real references lost.

**What this leaves.** The code-comment surface is now worth sweeping rather than
triaging — the remaining 116 Rust `unknown` are absolute and out-of-project paths,
not classifier noise. **Two** items are still open and each needs a decision, not
more measurement: four real stale citations the non-Rust scan found in
`scripts/` and `tests/`, and the sweep itself.

The third — the `//` marker defect — is **fixed** (`148aabe6`, narrow candidate:
count non-empty segments rather than slashes;
`docs/issues/archive/2026-08-15-audit-doc-refs-classifies-comment-markers-as-paths.md`).
The broad candidate was rejected because it risks Windows UNC paths.

**The measurement discipline recorded here was wrong, and is retracted
(2026-08-16).** It read: *"repo-wide scans report `degraded: true` at 276+ files
while scoped ones do not, so subset scans are not merely cheaper but strictly
more trustworthy."* Both halves fail.

The threshold is not a threshold: a ~40-file scan degraded and a ~3-file scan
did not, minutes apart, with no change in server state ([[tracker-hygiene-log:HY-6]] in
`docs/trackers/tracker-hygiene-log.md`). Reading the source settled why — the
flag is raised by three call sites in `note_degraded`, and **scan size is only a
proxy for how many chances a run had to hit one of them**. A bigger scan meets a
mid-index server more often; nothing about the server differs.

And "strictly more trustworthy" inverts what the flag means. `degraded` says
*coverage was incomplete* — a mid-index server silently costs 60-69 resolutions
— not that the results reported are false. A scoped scan that returns
`degraded: false` has fewer refs and no more per-ref reliability; preferring it
for trust reasons trades away coverage for a cleaner-looking flag.

The field itself was also lying: it was named `lsp_languages_offline` while one
of its three causes fires on a branch where the server **answered**. Renamed to
`lsp_languages_degraded` with a per-language `degraded_causes` map in
`56fe1dd4` — a scan can now say `lsp_behind_index` (re-run resolves it) rather
than implying the server is down.
