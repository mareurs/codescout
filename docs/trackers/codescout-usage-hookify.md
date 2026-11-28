---
kind: tracker
status: active
title: Codescout Usage Hookify Candidates — H-N Log
tags:
- pika
- hookify
- promotion-candidates
entry_high_water_H: 16
entry_prefix: H
expects_augmentation: docs/augmentations/docs-trackers-codescout-usage-hookify.yaml
---

# Codescout Usage Hookify Candidates — H-N Log

Patterns observed across U-N entries that earn substrate enforcement.
Format: the buddy plugin's `codescout-pika` skill, `SKILL.md` § Tracker
Format (`../claude-plugins/buddy/skills/codescout-pika/SKILL.md`). Each H-N is gated by `Promote-when` before graduating to a real
`/hookify` rule.

---

### H-1 — Deny piped `run_command` (warn first)

**Pattern:** `run_command` invoked with a shell command whose body matches
`\| (head|tail|wc|grep)\b` (and likely also `awk|sed`). The pipe filters
MCP `run_command` output instead of using the `@cmd_*` buffer system.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-1]]** — 45 slips in one session (`753e9a4a`), single-shape predicate.
  Backing rows: `pika_observations.cc_session_id='753e9a4a-a81f-4cf2-aeaa-a3877d35d1ce'`
  AND `subkind='iron_law_3'` (45 rows; originally 50, 5 self-matches
  retroactively deleted 2026-05-17 — see [[codescout-usage-frictions-2026-q2:U-1]] *Post-cleanup note*).
- **Smoke-scan observational** — 3090 historical pipe-shaped `run_command`
  calls in `.codescout/usage.db` across the whole project, recorded in
  `docs/trackers/archive/pika-phase-1-validation.md`. This is observational
  (no per-call judgment), not verdict-bearing. Used only as
  cross-session shape confirmation, not as the sole basis for promotion.

**Proposed hookify rule:**

- **Predicate:** tool name `run_command`, command body regex
  `\|\s*(head|tail|wc|grep|awk|sed)\b`.
- **Decision:** `warn` (not `deny` at first ship — pipes are legitimate
  inside `bash -c "…|…"` script bodies; deny would punish script-internal
  pipelines that have nothing to do with Iron Law 3).
- **Reason text:** *"Iron Law 3: `run_command` output piped to a filter.
  Run the command bare and query the returned `@cmd_*` buffer in a
  follow-up call (e.g. `grep FAILED @cmd_abc`). The buffer system exists
  to save context — use it."*

**Promote-when:**
- A second user-asked scan (different session) writes ≥10 IL3 slip rows
  with the same predicate shape, AND
- The `warn` rule has shipped and run for ≥1 session without false-positive
  complaints on script-internal pipes; then promote `warn` → `deny`.

**Status:** **NOT shipped as a companion deny — warn-only.** (Was recorded `shipped (deny) — 2026-05-18`; the 2026-06-11 pika audit flagged that as stale and left the cause unconfirmed.)

⚠️ **Resolved 2026-08-06 — the deny hook was orphaned by the `.sh` → `.mjs` port.** Verified at the source, not inferred:

- `hooks/hooks.json:94` registers `${CLAUDE_PLUGIN_ROOT}/hooks/il3-warn-hook.mjs`.
- `hooks/il3-warn-hook.mjs:2` — *"Port of il3-warn-hook.sh. Advisory only: allows the call, injects a context"*.
- `hooks/il3-deny-hook.sh` is present on disk, absent from `hooks.json`, and is still `.sh` while every registered hook in that directory has migrated to `.mjs`.

So the answer to the audit's open question is **neither reverted nor never-registered**: the migration ported the *warn* variant forward and left the *deny* variant behind in the old language. Nothing chose warn-only — it is migration residue. The hard deny observed in practice is codescout's **server-side `run_command` gate**, confirmed live ×4 in the 2026-08-06 session ([[codescout-usage-frictions-2026-q2:U-30]]): each rejection arrived as a companion `additionalContext` warning followed by a server `IL3 violation — … BLOCKED`.

**Why warn-only is worse than it looks.** Because the companion allows the call, its warning is delivered as context *on an already-committed call* — the model reads the rule after choosing the shape, which is the position where a warning changes least. The server then rejects, so the user pays two round-trips for one mistake. Deny at the hook layer with the corrected command pre-composed would cost one.

**Next action (pick one, do not leave both):**
1. Port `il3-deny-hook.sh` → `il3-deny-hook.mjs` and register it in `hooks.json`, keeping the bounded-LHS carve-out (`ls`/`cat`/`awk`/`sed`/`find -maxdepth N`) and the script-internal-pipe exemption that motivated `warn` originally; or
2. Delete `il3-deny-hook.sh`, accept server-side denial as the only gate, and stop describing companion IL3 as a deny rule anywhere.

Option 1 is the better trade only if the hook can also *rewrite* — a deny that merely repeats the server's verdict earlier saves nothing but a little latency. [[codescout-usage-frictions-2026-q2:U-30]]'s cases 2 and 3 (compound commands whose first clause is bounded, unbounded pipe hiding in a later clause) are the shapes any new predicate must catch.

**Promotion evidence:**
- [[codescout-usage-frictions-2026-q2:U-1]]: 45 strikes in one session (session `753e9a4a`), warn-mode caught all.
- [[codescout-usage-frictions-2026-q2:U-3]]: 9 strikes across this session (2026-05-18) despite explicit Pika
  warnings on each. Warn-mode failed to change behavior within a single
  long session — the buffer-query habit did not stick.
- Cumulative ≥50 slip rows across 3 sessions matches the strict
  ≥10-cross-session-rows criterion (52 > 10). FP rate under warn:
  zero documented complaints over multiple weeks of shipping.
- Deny hook tested locally before swap: positive case emits
  `permissionDecision: "deny"`, jq/yq pipes silently allowed,
  no-pipe commands silently allowed.

**Hook details:**
- File: `claude-plugins/codescout-companion/hooks/il3-deny-hook.sh`
  (copy of the warn variant with `additionalContext` → `permissionDecision:
  "deny" + permissionDecisionReason`).
- `hooks.json` PreToolUse matcher `mcp__.*__run_command` now points at
  the deny script.
- Warn variant (`il3-warn-hook.sh`) preserved in git history for
  emergency revert; not registered in `hooks.json`.

**Notes:**
- The 45-row evidence covers 8 command families (`git`, `find`, `cargo`,
  `ls`, `grep`, `cat @<buffer>`, `diff`, other) — the predicate is
  command-family-agnostic, which means a single regex catches all of them
  without per-family tuning. (`sqlite3` was a 9th family pre-cleanup but
  all 5 of its rows were Pika self-matches and were deleted.)
- 2 of the 45 (cat-buffer family) already use a `@file_*` reference but
  then pipe its content through `jq | wc -c` or `jq | head`. The hookify
  rule still applies — the violation is the trailing pipe, not the input.


---

### H-2 — Deny `read_file` on `.md` (direct deny, no warn stage)

**Pattern:** `read_file` invoked with a path ending in `.md`. Already
hard-rejected by the in-server tool gate (`"Use read_markdown for
markdown files"`), but the rejection costs a tool round-trip + leaves
a row in `tool_calls`. Hookify catches it pre-call.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-2]]** — 3 same-turn slips in session `42874b1a`, all blocked by
  the in-server gate. Backing rows:
  `pika_observations.subkind='read_file_markdown'` (3 rows).
- **Cross-session shape confirmation (deferred):** no second-session
  data yet. H-2 stays `proposed` until a second session writes ≥1
  more `read_file_markdown` slip.

**Proposed hookify rule:**

- **Predicate:** tool name `read_file`, `path` matches regex `\.md$`.
- **Decision:** `deny` straight off (skip the `warn` stage that H-1
  used). Justification: the in-server tool gate *already* hard-rejects
  this — there is no legitimate `read_file(*.md)` call. `warn` is
  redundant; `deny` saves the round-trip.
- **Reason text:** *"Markdown files must use `read_markdown(path)` —
  heading-addressed, size-adaptive, slice-able. `read_file` on `.md`
  is hard-rejected by the in-server gate; calling it costs a wasted
  round-trip and a `tool_calls` row. Use `read_markdown` first try."*

**Promote-when:**
- A second user-asked scan (different `cc_session_id`) writes ≥1 more
  `read_file_markdown` slip row, confirming the pattern is not
  session-local quirk. (Lower bar than H-1's ≥10 because the in-server
  gate already certifies the predicate is universally invalid.)

**Status:** **shipped (deny) — 2026-05-24 (claude-plugins:4587283d).**

**Promotion evidence:**
- [[codescout-usage-frictions-2026-q2:U-2]]: 3 same-turn slips in session `42874b1a`, all blocked by the in-server gate's "Use read_markdown for markdown files" rejection. Same-turn recurrence (3 slips before the in-server rejection changed behavior) was the decisive signal — substrate-route required.
- The original Promote-when bar required "a second user-asked scan (different cc_session_id) writes ≥1 more read_file_markdown slip row". That bar was inherited from H-1's shape but doesn't actually apply here: the in-server gate already certifies the predicate is universally invalid, so the "session-local quirk" concern is N/A. Shipping ahead of the literal bar with this rationale; revising the H-2 Promote-when to "in-server gate confirms predicate universally invalid + ≥1 same-turn recurrence" would have been the methodologically clean alternative but yields the same outcome.

**Hook details:**
- File: `claude-plugins/codescout-companion/hooks/il4-deny-hook.sh` (50 lines, mirrors `il3-deny-hook.sh` shape).
- Predicate: `tool_name` matches `mcp__.*__read_file` AND `tool_input.path` ends in `.md` / `.MD` / `.Md` / `.mD` (case-insensitive `.md` suffix).
- Narrow ship: `.markdown` and `.mdx` extensions NOT matched. Add if usage data shows demand — currently zero observed slips on those extensions.
- Tests: `il4-deny-hook.test.sh` covers 18 cases (deny variants, source-ext allows, narrow-ship allows, wrong-tool sentinels, malformed input). 18/18 PASS.
- `hooks.json` PreToolUse matcher `mcp__.*__read_file` now points at `il4-deny-hook.sh`. Placed immediately after the IL3 entry for symmetry.

**Notes:**
- Asymmetry with H-1: H-1 started `warn` because pipes are legitimate
  inside `bash -c "…|…"` script bodies. H-2 has no analogous
  false-positive — `.md` is `.md`. Direct-deny is correct first ship.
- Same-turn recurrence (3 slips in one turn) is the dominant signal,
  not cross-session count. The model did not learn from the first
  in-server rejection within the turn — memory route too slow;
  substrate route required.

**Valid:** dated 2026-09-02

**Re-verified 2026-09-02 — still shipped and wired; the § *Hook details* above are stale in their
specifics.** The hook is `hooks/il4-deny-hook.mjs`, a **Node** script, not the
`il4-deny-hook.sh` ("50 lines, mirrors `il3-deny-hook.sh` shape") this entry describes; it was
ported at some point and nothing updated the prose. `hooks.json:103` points at the `.mjs` correctly.
The test file is still `il4-deny-hook.test.sh`, which is what makes the drift look like a missing
script rather than a rename.

**I nearly filed a broken-hook bug off that.** A targeted `ls` of the path this entry names returned
*No such file or directory* while its test file sat beside it and `hooks.json` still matched
`il4-deny-hook` — a shape that reads exactly like a live PreToolUse matcher pointing at nothing. What
corrected it was iterating **every** script `hooks.json` references and checking each for existence:
zero missing. A lookup scoped to one name cannot distinguish *gone* from *renamed*; a check over the
whole namespace can. Second occurrence of that exact save within ten minutes — see `I-4`'s
label-vs-content table — which is `R-3` twice in one sweep.



---

### H-3 — Lint must cover companion plugin surfaces for stale tool names

**Pattern:** any token in `claude-plugins/codescout-companion/hooks/*.sh` (or other companion text surfaces) that *looks like* a codescout tool name must resolve to a real tool in the current binary. The project's existing `prompt_surfaces_reference_only_real_tools` lint covers `source.md` + `builders.rs` but **not** the companion-plugin surfaces — companion lives in a sibling repo and is rendered into context via hook output at session start.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-6]]** — companion `hooks/session-start.sh` cites `replace_symbol` / `insert_code` / `remove_symbol`, none of which are registered tool handles. Real handle is `edit_code` (consolidated). Direct drift caused by the gap in lint coverage. **Fixed in claude-plugins:bd20a8a (2026-05-23)** for the text-drift surface only; the lint extension that would have prevented this remains unbuilt.
- **[[codescout-usage-frictions-2026-q2:U-14]]** — same root cause, second surface: `hooks/hooks.json:25` matcher + `hooks/worktree-write-guard.sh:19` case statement alternate over four nonexistent tool handles. Runtime safety failure (modern write tools slip past the worktree-write-guard silently). **Open** — pending matcher-fix commit + worktree test coverage.
- **Cross-reference:** project CLAUDE.md § "Prompt Surface Consistency" already documents the "distance-from-change" problem this lint exists to prevent. The lint just hasn't followed the surface to the companion repo yet.

**Promote-when criterion now satisfied (2026-05-23):** two confirmed instances of companion-side stale-tool-name drift in two different surface types (text + matcher). The lint extension should be drafted and landed.

**Proposed hookify rule:**

- **Predicate:** post-build CI step that captures the rendered output of companion hooks (`session-start.sh`, `subagent-guidance.sh`, `semantic-tool-router.sh`) and lints any token matching the regex `\b[a-z_]+(_symbol|_code|_file|_markdown)\b` against the live MCP tool registry.
- **Decision:** `deny` (CI fails on unknown handle).
- **Reason text:** *"companion hook references nonexistent codescout tool `<name>` — confirm against the live MCP tool registry (`cargo run -- list-tools` or equivalent) or update the hook to cite a real handle."*
- **Implementation paths:**
  1. *In codescout repo*: extend `server::tests::prompt_surfaces_reference_only_real_tools` to ALSO read companion hook scripts from a configured path (env var `COMPANION_PATH` or workspace sibling lookup). Best place to run: pre-publish.
  2. *In companion repo*: add a CI step that clones codescout, builds it, dumps tool names, and lints `hooks/*.sh` against the dump. Best place to run: pre-merge in companion.

  Both are valid; (2) is more decoupled (companion owns its own lint) but requires companion CI to build codescout. (1) is more centralized but couples the two repos.

**Promote-when:** lint extension is drafted and ready to land; OR a second instance of companion-side stale-tool-name drift surfaces (whichever comes first). Current threshold: 1 confirmed ([[codescout-usage-frictions-2026-q2:U-6]]); a second instance would force the issue.

**Status:** **shipped (deny) — 2026-05-23.** Test landed at `src/server.rs::tests::companion_surfaces_reference_only_real_tools` (codescout:257d1236) with three layers: positive `mcp__codescout__<name>` matcher check, `*__<name>` case-statement filter check, and known-stale-name sentinel. Walks `../claude-plugins/codescout-companion/hooks/*.sh` + `hooks.json`; skips gracefully when the sibling repo is missing.

**Architectural decision (Snow Lion):** lint lives in codescout, reads companion via stable `../claude-plugins/` relative path. Chosen over alternatives (lint-in-companion, shared tool-list artifact) because the read is opt-in with graceful skip, the runtime dependency direction stays clean (companion → codescout), and a single CI run catches both surfaces.

**Caught latent drift on first run** (validates the design):
- `hooks.json:70` — pre-edit-hint matcher still cited `replace_symbol` (missed by [[codescout-usage-frictions-2026-q2:U-14]] fix)
- `pre-edit-hint.sh` — header comment + hint text still cited `replace_symbol`

Both fixed in claude-plugins:c95adee. The companion side is now caught up; future drift surfaces immediately in CI.

**Filters added** (lint-FP control, similar to H-5 precursor work):
- Skip `*.test.sh` files (regression sentinels that intentionally cite stale names)
- Allowlist `activate_project` as a host-harness equivalent of codescout's `workspace`
- Scrub shell `#` comments before stale-name check (lets header docs explain consolidation history)

**Notes:** the existing repo-side lint (`prompt_surfaces_reference_only_real_tools`) has a per-token allowlist for non-tool identifiers (param names, etc.). Companion-side lint must mirror that allowlist or expose it as configuration to prevent false positives on legitimate non-tool tokens.



### H-4 — Drop companion compression-reminder once server-instructions survive compaction

**Pattern (original framing):** the companion `SessionStart` hook duplicates Iron Laws content already canonical in `src/prompts/source.md::server_instructions`. Multiple copies in context — three by [[codescout-usage-frictions-2026-q2:U-4]]'s count — looked like drift ([[codescout-usage-frictions-2026-q2:U-5]], [[codescout-usage-frictions-2026-q2:U-6]]), token bloat, and an inversion of "canonical is the source of truth."

**Confirming data (preserved for history):**
- **[[codescout-usage-frictions-2026-q2:U-4]]** (triplication: canonical + companion + buddy).
- **[[codescout-usage-frictions-2026-q2:U-5]]** (compression-reminder dropped the bounded-LHS carve-out for Law 3 — derived surface lost precision).
- **[[codescout-usage-frictions-2026-q2:U-6]]** (compression-reminder cited stale tool names — derived surface drifted faster than canonical).

**Status:** **wontfix — measurement disproved the original predicate (2026-05-23).**

Per `docs/architecture/mcp-channel-caps.md`, the canonical `server_instructions` is delivered ONCE at MCP `initialize` and capped at ~2 KB. After `/compact`, the client does not re-send `initialize`; it reuses the existing session, so the initial response is **not re-served**. The summarized post-compact context contains only whatever the harness compressed.

That makes the companion compression-reminder load-bearing as the **post-compact safety net** — the SessionStart hook re-fires on resume, restoring the Iron Laws in a compact-friendly bullet form. Dropping it would leave the post-compact model without a tool-rules anchor.

**Revised verdict:** keep the companion compression-reminder. The triplication identified in [[codescout-usage-frictions-2026-q2:U-4]] is correctly layered defense, not redundancy. To prevent drift between the three copies, **H-3 now provides the lint** (companion-surface tool-name check, shipped codescout:257d1236) — drift in the companion copy surfaces as a CI failure rather than silent inconsistency.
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
- Once active, this hook closes the loop on [[codescout-usage-frictions-2026-q2:U-7]] by making the failure mode loud at PR time instead of session time. The companion to H-3 (which catches tool-name drift in companion surfaces): H-5 catches path/link/symbol drift in doc surfaces.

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


### H-6 — Audit classifier: reader-side / placeholder path FP class

**Pattern:** `audit_doc_refs` treats every path-shaped string as a candidate for resolution against the project's `git_root`. Two doc surfaces violate that assumption:
1. **Instructional placeholders** — `path/to/copilot-codescout`, `path/to/codescout/Skills` etc. The doc explicitly tells the reader these are placeholders (line 22 of `docs/agents/copilot.md`: *"as a placeholder for wherever you cloned it"*). Resolver can't know that, reports `missing → hi-sev`.
2. **Reader-side repo paths** — agent-onboarding docs cite `.github/skills/`, `.github/agents/`, `.github/hooks/`, `.vscode/mcp.json` as paths to create in the *reader's* repo, not codescout's. Same structural shape as a real local path; resolver reports missing.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-17]]** — Post-fix (faa77dd7) measurement: hi-sev concentrated in `docs/agents/copilot.md` (20), `docs/agents/claude-code.md` (14), `docs/agents/cursor.md` (3). The `path/to/` filter dropped 5 placeholder FPs in copilot.md; the residual ~37 are reader-side paths (`.github/...`, `.vscode/mcp.json`, `.cursor/mcp.json`, `.cursor/rules/`) across all three agent-onboarding docs. Bug is in the audit, not in the docs.
- **[[codescout-usage-frictions-2026-q2:U-15]]** — prior FP class of the same family (`origin/master` git refs misclassified as paths). Established the pattern: `looks_like_path` accumulates reject-prefix rules.

**Proposed hookify rule:** layered fix, ship cheapest first.

- **(A) Placeholder prefix reject** — extend `looks_like_path` to reject `path/to/` prefix (catches ~6 of 39 FPs in agent docs). One-line addition in `src/librarian/tools/audit_doc_refs/parser.rs`, next to the existing `origin/` / `upstream/` rejections. **Shipped** with this entry — codescout:faa77dd7.
- **(B) Per-doc opt-out via frontmatter** — recognize `audit_file_paths: false` in markdown frontmatter to skip path resolution for that file. Cleanest long-term: lets each doc owner declare reader-side intent. Requires parser to read frontmatter, schema docs, and a per-finding suppression mechanism.
- **(C) Default scope exclusion** — exclude `docs/agents/**` from `DEFAULT_AUDIT_GLOBS` (currently `["docs/**/*.md", "CLAUDE.md", "**/CLAUDE.md", "**/README.md"]`). Cheapest catch-the-rest fix but loses coverage for any *real* drift inside agent docs.

**Recommendation:** ship (A) now (small, same shape as [[codescout-usage-frictions-2026-q2:U-15]] fixes, low risk). Defer (B) vs (C) to a design call — (B) is more principled but more code; (C) is one-line but lossy. Empirical input needed: are there any *real* drift findings in `docs/agents/*.md` that (C) would silence? If no, (C) is safe; if yes, (B) is required.

**Promote-when:**
- **(A) → shipped** when the parser test `parser_rejects_path_to_placeholder` lands on `master`.
- **(B) or (C) → shipped** when one of:
  - A third reader-side / placeholder FP class lands in U-N (suggests the reject-prefix list approach won't scale).
  - The hi-sev count from agent docs blocks H-5's deny-stage promotion in practice (i.e. clean CI is otherwise within reach but agent-doc FPs are the residual).

**Status:** **shipped — 2026-05-24.**

- **(A) Placeholder prefix reject** — **shipped** codescout:faa77dd7. Catches `path/to/X` placeholders in `looks_like_path`. Dropped ~5 placeholder FPs.
- **(C) Default scope exclusion** — **shipped** codescout:9fa04f0b. New constant `DEFAULT_AUDIT_EXCLUDES = ["docs/agents/**"]` applied only when `args.paths` is None. Explicit `paths` argument bypasses the exclusion so callers can audit the subtree on demand. Tests: `default_scan_excludes_docs_agents` + `explicit_paths_override_default_exclude`. Dropped ~29 hi-sev refs.
- **(B) Per-doc frontmatter opt-out** — **not shipped, deferred indefinitely.** Cleaner per-doc design but (C) was sufficient: with `docs/agents/**` excluded by default, the only place the reader-side FP class would resurface is a new sibling directory of agent docs (e.g. `docs/integrations/`). At that point either extend the exclude constant or reconsider (B).

**Adjacent discoveries during the [[codescout-usage-frictions-2026-q2:U-17]] triage that landed in their own commits:**
- **Class B resolver fix** (codescout:68840b4b) — was NOT in the original H-6 scope. Surfaced during the docs/agents FP categorization: 8 of the 40 hi-sev refs were `../manual/...` cross-doc links that the resolver was joining to repo_root instead of `md_file.parent()`. Real audit bug; benefits the whole project. Tests: `resolver_link_with_dot_dot_resolves_relative_to_md_file_parent` + 2 siblings.
- **docs/agents/*.md content refresh** (codescout:01ec2890) — stale tool-name references (`list_symbols` × 5, `find_symbol` × 3, `search_pattern`, `find_file`) and an incorrect multi-project workspace.toml example. These would have been silent drift if the audit FPs had stayed in the way.

**Notes:**
- This is the third FP class identified in the audit. First two ([[codescout-usage-frictions-2026-q2:U-15]]: Rust `::` separator + git refs) shipped 61bc678b. Pattern is clear: classifier needs an extensible reject mechanism. Could justify a refactor into a single `REJECT_PREFIXES: &[&str]` constant + iter check; not done now to minimize blast radius.
- The classifier-can't-model-intent diagnosis is the **persistent** root cause. Each FP class is a symptom; the deeper question is whether `audit_doc_refs` should ever resolve paths it didn't explicitly recognize as local-intent. An "allowlist" approach (only resolve paths matching `^(src|docs|tests|scripts|target|Cargo)/`) would invert the current default — would need its own design call.


### H-7 — Do NOT deny `read_file` on source extensions (rejected); at most warn on full no-range large-source reads

**Pattern:** A transient proposal this session was to deny `read_file` on source extensions (`.rs/.kt/.ts/.go/…`), mirroring H-2's `.md` deny. Investigation **rejects** it.

**Confirming data:**
- **[[codescout-usage-frictions-2026-q2:U-27]]** — `usage.db` across 4 projects: source `read_file` is 82–94% sliced line-range reads; imports / glue / macros / lossy-language reads have **no `symbols` equivalent**. A blanket deny would block the legitimate majority.
- Mechanism: `read_full_file` already redirects large full-reads to a symbol outline and emits a "prefer symbols" hint on small ones — the only waste case is *already* self-governed. A deny is redundant where it would be safe and harmful where it would bite.

**Proposed hookify rule:** **none (rejected).** If anything, a *warn* (never deny), scoped to the narrow predicate below — and even that is low-value given the tool's self-governance:
- **Predicate:** `read_file` with a source extension AND no `start_line`/`end_line`/`offset`/`limit` AND the file is indexed & large.
- **Decision:** warn only.
- **Reason text:** "Full read of a large source file returns the symbols outline anyway — use symbols(path) for structure, symbols(name=…, include_body=true) for a body, or a line range for imports/glue."

**Promote-when:** do NOT promote. Revisit only if `usage.db` shows a *recurring, costly* full-no-range large-source read pattern the tool's own redirect fails to curb.

**Status:** **deferred — rejected by design (tool self-governs).** Contrast H-2: the `.md` deny is correct because `read_markdown` *fully supersedes* `read_file` for markdown. No analogous superseding tool exists for source — `symbols` is a lossy projection, not a replacement.

**Adjacent (sibling F-22):** `pika_observations` keys on errors, not silent-`success`, so silent-success misuse is invisible to a Pika scan (F-22 filed a follow-up). Relevant here: a future warn-hook would be the *only* way to observe the full-no-range pattern, since the DB scan structurally cannot.


### H-8 — Native `Bash` is invisible to `usage.db`, so no Pika scan can measure shell-mediated tool misuse — and an eval is live on exactly that axis

**Pattern:** Every H-N above proposes a hook whose value is judged against `usage.db`. That instrument records **codescout MCP calls only**. When shell work goes through native `Bash` rather than `run_command`, it leaves no row — so any misuse committed through the shell is not merely under-counted, it is **structurally unobservable**, and a Pika scan returns a clean, plausible number rather than an error.

**Confirming data (measured 2026-09-01, this repo):**

```
sqlite3 .codescout/usage.db \
  "SELECT COUNT(*), SUM(tool_name LIKE '%ash%'), COUNT(DISTINCT tool_name) FROM tool_calls;"
→ 52769 | 0 | 26
```

**52,769** recorded calls, **zero** matching `%ash%`, 26 distinct tool names — all codescout tools (`run_command` 19,398; `grep` 5,694; `read_file` 5,213; `symbols` 4,394). Re-derived here rather than carried from memory `gotchas`, which asserts the same thing dated 2026-08-27.

Session evidence, **corrected downward by `H-7` and stated with its unit**: this session committed **3** Iron-Law-1 violations through `Bash` where a codescout tool fully supersedes — one `awk` range-extraction of a function body (`symbols(name="seed_ledger", include_body=true)` returns the same body *plus* the doc comment the awk range silently dropped, verified by running it), and two `grep -n '<symbol>'` on a `.rs` file (`references(symbol, path)` / `grep(pattern, path)`). The count was first written as **5**; `H-7` adjudicates the other two out — they were `read_file` line-range reads, which is precisely the 82–94% sliced-read class `H-7` measured and defended. The inflated figure is recorded because it is the failure this entry is about: the number was assembled by someone who had not yet read the ledger's own prior ruling.

**This does NOT contradict `H-7`; it is the half `H-7` could not see.** `H-7` rejected denying `read_file` on source extensions on measured grounds — `symbols` is a lossy projection, not a replacement, and the tool already self-governs via `read_full_file`'s redirect. All three of those properties are properties of **a codescout tool**. Native `Bash` has none of them: no redirect, no hint, no row. `H-7`'s own closing note already names the shape — *"`pika_observations` keys on errors, not silent-`success`, so silent-success misuse is invisible to a Pika scan"* — and this is that argument one layer out, where the blindness is total rather than partial.

**Why it is urgent rather than tidy:** `CLAUDE.md` records `security.shell_command_mode` as a **live eval arm** — the project is actively measuring native `Bash` against `run_command` and has not ruled. The instrument that would settle it can see **one arm**. Any verdict drawn from `usage.db` during this evaluation is a comparison between a measured arm and an unmeasured one, and it will read as a clean result. That is a measurement-integrity defect under an in-flight decision, not a hook wish.

**Proposed hookify rule — a RECORDER, not a gate:**

- **Predicate:** `PostToolUse` on native `Bash`.
- **Decision:** neither `deny` nor `warn` — **record**. Write a `tool_calls` row with `tool_name='bash'`, the command's first token, and a classification of the argument's extension, so the existing schema can see the arm.
- **Reason text:** none surfaced to the agent. A recorder that nags is a warn hook wearing a disguise, and `H-7` is the standing evidence that warns on this surface are low-value.

**Explicitly NOT proposing a deny on `Bash`-reads-of-source.** Two reasons, and the second is the one that would have bitten: `H-7`'s reasoning partly transfers even though its evidence does not; and a deny keyed on "Bash touches `*.rs`" would have blocked this session's `sed -i` mutation runs, which were the work rather than the mistake (`bug-fix-session-log:F-94` is their product). **Gate nothing until the recorder has produced a base rate** — proposing a threshold before the measurement is what `H-7` had to spend a `usage.db` sweep to undo.

**Promote-when:** the recorder ships and 2+ weeks of rows exist. *Then* ask whether a warn is justified, against a real denominator. If the `shell_command_mode` eval concludes before that, the recorder is still the thing that makes the conclusion checkable afterwards.

**Status:** proposed — recorder only; no gate, no threshold, no carve-out yet.

**Valid:** dated 2026-09-01

**Rests on:** the `sqlite3` count above, run in this repo this session; `H-7`'s [[codescout-usage-frictions-2026-q2:U-27]] sweep for the adjudication that cut 5 → 3; and `CLAUDE.md` § *Companion Plugin* for `shell_command_mode` being an open arm rather than a setting.

### H-9 — When a token leaves the tree, grep the negative assertions that name it

**Trigger: a commit removes the last occurrence of an identifier, tool name, or emitted string —
OR a plan schedules one.** The plan-time form is the cheaper mode and the one that has actually
paid: measured 2026-09-02, `codescout-0a` ran this query pre-dispatch against a token Task 5 was
about to delete and found `src/librarian/catalog/augmentation.rs:3027` before the code moved. The
token does not have to be gone, only **scheduled**.

**Query — and it wants `-w`, measured:**

```
grep -rnw '!.*contains.*<token>' --include='*.rs' src/ tests/
```

**Why a hook and not a habit.** A negative assertion naming a deleted token becomes vacuously
true — permanently, silently, staying green. The author performing the deletion is the blind
party by construction: the diff enumerates removals, and the assertions that *mention* the token
are not in it. Nothing in deleting points backwards. Class recorded as `observer-blindness:OB-13`.

**The direction is load-bearing, and this is the line a reviewer will challenge.** Token →
assertions is a grep. Assertions → *"which will go vacuous"* is **not answerable**, because the
discriminator is who *owns* the token and ownership is not in the text. Measured 2026-09-02 by
attempting it: 121 negative containment assertions, 93 parseable, and the selector *"literal
appears only in its own file"* returned **28** — overwhelmingly **fixtures the test invented**
(`get.rs:1086` writes `"…## Beta\n\nbeta body\n"`, `:1095` asserts a heading-scoped read excludes
it: correct, discriminating, legitimately unique to that file). *"Somebody tried it and got 28
wrong answers"* is the one-line answer to *"why not just scan the assertions"*.

**A second check, cheaper than the first and covering what it cannot: grep the REPLACEMENT
needle.** The blindness recurs in the repair. Measured 2026-09-02 by `codescout-0a` (sessionId
`2cb44cd3`) against its own fix: it correctly diagnosed a vacuous assertion, prescribed the needle
`doc(action="event_create")`, and the reviewer then committed the exact regression the test guards
— which **passed**, because the prescribed needle closes the paren immediately while the guide
emits `doc(action="event_create", id=…` with a comma. Zero occurrences either way. It diagnosed a
vacuous assertion and prescribed one vacuous *by a different mechanism*, and its own account of why
is the rule: it demanded an observed RED of the implementer and never of its own repair.

**So: a needle is a claim that a string can appear.** Grep for it, and do not call the repair done
until the guard has been *seen* to fail. Fixed at `<!-- serves: doc.event_create`, with an observed
RED under the concatenation mutation.

**Do NOT propose "pair the absence test with a positive one" as the remedy.** `CLAUDE.md` §
*Testing Discipline* records that formulation as **superseded**, falsified by the `e6414362` run
which killed **six-for-zero** — absence assertions are monotone under removal, existence assertions
under widening, so one of each covers a property *zero* times. `get.rs:1086`/`:1095` looks like a
counterexample and is not: both assertions there run along the same axis (the scope of the returned
body), so widening trips one and narrowing the other. That is a property of *that pair's geometry*,
not of pairing — and noticing "here it works" is exactly how the superseded remedy was proposed the
first time. Raised by `codescout-0a` before it could reach a fix.

**Word boundaries are not a nicety — without them the hook gets ignored.** Measured on
`artifact_augment` (2026-09-02, main checkout): **122 matches / 27 files** bare against **46 / 17**
with `-w`. The 76-hit difference is entirely `artifact_augmentation`, the SQL table and its catalog
module, which must **survive** the tool's deletion untouched. A rename-checking hook that reports
the union will be ignored by its third user.

**And a token can live in two namespaces at once**, which `-w` does not fix. `artifact` is
simultaneously a tool name already renamed and a SQL table name that must not be, so
`column_exists(conn, "artifact", "abs_path")` (`migrate_v6.rs:33`) is a word-boundary hit the hook
must not act on. Namespace is not in the token.

**The anti-mention anchor and the vacuity trap pull opposite ways — say so, because a fix for one
creates the other.** `augmentation.rs:3027` deliberately anchors on the CALL SHAPE,
`!text.contains("artifact_augment(")` with the paren, and its own comment says why: *"`!contains
("augmentation")` fails on the correct hint, which mentions augmentation only to say none is
needed. Fourth time in two days that a keyword check counted a document's discussion of a token as
a use of it."* That paren is exactly what made the OTHER repair vacuous — `doc(action=
"event_create")` closes the paren while the guide emits `doc(action="event_create", id=…` with a
comma. **So: anchor tightly enough to exclude mentions, then grep the anchor to prove it can still
match.** Neither half is optional, and the second is the one that gets skipped.

**Measurement note, recorded because it is this month's own bug class:** `0a` measured 123/27 and
47/17 from a worktree; this repo's main checkout gives 122/27 and 46/17. Both derive the same
76-hit difference. The totals differ by one because the trees differ — see
`docs/issues/archive/2026-09-02-worktree-guard-refuses-writes-and-lets-unpinned-reads-through.md`. Neither
number is wrong; they answer questions about different trees, and a hook quoting one must say which.

**Status:** proposed. Warn-first; the trigger is rare enough that a deny stage is unwarranted until
a false-positive class is observed.

### H-10 — Warn at EDIT time when the target file is already dirty

**Valid:** dated 2026-09-09

Shipped rather than proposed: `codescout-companion/hooks/pre-edit-dirty-check.mjs`,
registered on `Edit|Write|mcp__codescout__(edit_code|edit_file|create_file)`
(`claude-plugins:813a28d`).

**The gap it fills is a phase, not a check.** `scripts/pre-commit-unreviewed-content.sh`
already refuses a pathspec commit carrying unstaged content — at COMMIT time, by which point
your edit and a peer's have merged in the working tree and the only move left is to
disentangle them. That file's own remedy table records that explicit pathspecs do **not**
defeat the co-edited-file layer (instance 5, `e0525462`), and the bug file says so directly:
*"It narrows the window, it does not close it."* This hook fires before entry into the window.

**Silent unless the path is dirty AND carries no marker from this session**, so ordinary work
sees nothing; one warning per path per session bounds the noise. The session marker is what
separates dirt you inherited from dirt you made — written on every edit, clean or dirty.

**It claims only what `git status --porcelain` proves, and deliberately does not name a peer.**
An earlier session of your own leaves an identical trace, and naming an unchecked cause ends
the search for the real one. It *names* `bundled/file-provenance.py` as the next step rather
than calling it: that scan costs ~7s, grows with the corpus, and on a solo checkout would fire
on the user's own stale edit.

**Ceiling, carried in the hook's header rather than only here.** Matchers see TOOL CALLS, so
`sed -i`, `tee` and heredoc writes through native `Bash` are invisible to it — a path agents
actually use, and the one the session that wrote this hook was using at the time. Linked
worktrees share no working tree, so a peer in one is neither visible nor a hazard. Already
committed peer work is not uncommitted state.

**Three guarded sites, each mutated on the production path, each killing a distinct test** —
drop the clean-status guard and *"clean file: silent"* reds; never write the marker and *"same
path twice"* plus *"dirt this session made"* red; treat git's `null` as dirty and *"non-git
dir: silent"* reds. Recorded because the four silence assertions passed **vacuously** before
the hook existed: no hook, no output, nothing for an absence assertion to catch. They
discriminate only because a fifth test proves the hook can speak.

**Status:** shipped, warn stage. Promotion to deny is unwarranted until a false-positive class
is observed — the bar this ledger already uses is zero warn-stage false positives across one
month. Registration resolves at process launch, so it is committed, not live, until a restart.

### H-11 — Name a zero whose selector could not have matched

**Valid:** dated 2026-09-09

Shipped: `codescout-companion/hooks/suspicious-zero-hint.mjs`, PostToolUse on `Bash`.
`claude-plugins:07bceca`, patch-id `df3244db91fd154b9e45c6836129e87fa9a7622b`.
`H-10`'s hook is `claude-plugins:813a28d`, patch-id `a7ae9efb9735afcc1c927acb496396d4892646c9`.
Both are on `origin/main`. The patch-ids are recorded beside them because a SHA is positional
and does not survive a rebase; re-derive with `git show <sha> | git patch-id --stable` if
either moves.

**The class.** `grep`, `awk` and `sed` match LINE BY LINE. A phrase that wraps across a newline
cannot match however present the text is; a range expression fails the same way when an
endpoint is not a line of its own. The zero is well-formed and reads as *not present* when it
means *could not be expressed* — `IC-18`, whose author-facing half is recorded as unmechanised
because an ad-hoc grep typed into a shell has no output surface on which to annotate its own
scope. **A PostToolUse hook is that surface**, which is the contribution here; the class was
already named.

**Why it does not fire on every zero.** `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md (deleted; git log --all -- docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md finds it)`
clause 2 (the decision is now `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`) — *"a warning on every zero is equivalent to no warning"* — and its Alternative 3
pre-rejects a blanket every-zero rule because no mechanical check can decide which negatives are
trustworthy. So this does not try. It fires only where the **selector itself** carries a
line-structure assumption: a multi-word phrase, or a range. A single-token miss is silent, and
that is an assertion, not an intention.

**Why not `run_command`, and why the ADR is untouched.** The first design annotated zeros in
codescout's `run_command`, citing the ADR's own *Revisit-when* trigger. Two things killed it.
The trigger governs the ADR's population — codescout's `grep` and `symbols` — and both measured
cases came from native `Bash`, so citing them would have forced evidence into the
nearest-sounding class. And a `run_command` mechanism **would not have caught either case**, for
the same reason. A shell result is not a codescout tool result, so the ADR's population is
untouched and needs no amendment.

**Measured, 2026-09-09, twice in one evening in two sessions** — a `grep` for a phrase that
wrapped in the file, diagnosed *"wrong tree"* when the tree was right; and an `awk` range over an
**index** file whose entries live in 22 per-class files, diagnosed *"[[ic-18-selector-narrower-than-its-population:IC-18]] is a table row"* when
that file has no entry sections at all. Neither was resolved by a better selector; both by
opening the artifact, after a second party intervened. Both wrong diagnoses were plausible enough
to **stop the search**, which is what makes this worth a mechanism rather than a resolution to
read more carefully.

**A test that was green and measuring nothing.** The third mutation — deleting the search-tool
gate — initially killed no test. The gate's test used `ls -la /some/empty/dir`, which has no
quoted argument, so the hook exited at the *pattern* gate and the tool gate was never reached.
Rewritten to `echo 'a long phrase here'`, where every other predicate is satisfied and only
*"echo is not a searcher"* can produce the silence; it then killed the mutation. Recorded because
the suite was green throughout, and because it is the same shape as the defect the hook exists
to catch.

**Status:** shipped, warn stage. Registration resolves at process launch, so it is committed, not
live, until a Claude Code restart — verified by disagreement rather than assumed: a live `Bash`
call satisfying every predicate was silent, while the identical input piped straight to the hook
emitted correctly. Sound code, absent registration.


### H-12 — Run the hook suite in CI, behind a deny-list that cannot rot into silence

**Status:** shipped. `claude-plugins:502365e` — a `full-suite` job in
`.github/workflows/cross-platform-hooks.yml` running `tests/run-all.sh` on ubuntu-latest.

**The gap was not that the suite was failing.** It was green and **unreachable**: CI ran 2
suites on 3 OSes while the runner discovers 43, so every hook suite in the repo was green on
its author's laptop and silent on everyone else's change. Locally those two states are
indistinguishable, which is § *Testing Discipline*'s *loudness is a property of a PATH*
applied to a whole suite rather than to one alarm.

**What the measurement found, and it was not what I went looking for.** Running the suite
under an empty `HOME` — the shape of a fresh runner — fails exactly **five** suites, all
reading ambient `~/.claude*` through `detect.mjs`'s `HOME` / `CLAUDE_CONFIG_DIR` resolution.
Real `HOME`: 43 pass. Empty `HOME`: those five fail, the other 38 pass. A hermeticity defect
in the tests, not a defect in the hooks — they are not known-broken and must not be read so.

**Filed nowhere new.** `claude-plugins:docs/issues/2026-08-05-test-run-all-pre-existing-failures-under-fresh-wsl.md`
already owned it as a `zombie` whose re-open trigger read *"a non-Arch host, **or CI widened
to the full suite set**"* — this work is the second half of that trigger, so the bug was
re-opened and 5 of its 16 never-root-caused suites now have a cause. Found on the very
machine class whose three green runs that file correctly refused to accept as evidence: the
variable was never the OS, it was the ambient profile.

**The deny-list is the design, not a detail.** `CS_TEST_SKIP` excludes by name, so discovery
stays glob-driven and a suite added tomorrow is covered **by default** — an allow-list would
silently un-cover every future suite, the same failure the runner's own `nullglob` guard
exists to prevent one layer down. `run-all.sh` now prints what it skipped, and **exits
non-zero when a listed name matches no discovered suite**, so renaming a suite cannot convert
the exclusion into silence. Both behaviours verified by exit code rather than by reading the
script — 1 for a stale name, 0 for the CI shape under an empty `HOME`.

**What it does not buy:** the five stay uncovered, and 11 of the original 16 still require a
WSL host to observe. Remaining work is in the bug — pin `HOME` per run as
`tests/test-pre-edit-hint.sh` already does, then delete each name from the list.

**Rests on:** § *Testing Discipline* — an alarm nothing reaches is exactly as informative as
no alarm; and ADR-2026-08-27's clause that a negative result must name its scope, which is
why the skip list is printed rather than applied quietly.

**Valid:** conditional — the five suites become hermetic and the deny-list empties

### H-13 — Gate the `entry_prefix:` declaration itself — a "decide before adding more" warning has no trigger, and thirteen arrived while it said so

**Valid:** invariant

**Status:** proposed · **Surface:** `scripts/pre-commit-ledger-counts.py` (or a sibling rule in the
same runner)

**The observation, measured 2026-09-13 at tree `34274412`.** `docs/TAXONOMY.md` § *Main taxonomy*
carries a ⚠️ block reading *"One session log declared `entry_prefix: [F, W]` … Decide it
deliberately before adding more."* Fourteen declare it — three inline as
`entry_prefix: ["F", "W"]`, eleven as a block sequence. So **thirteen arrived while the warning said
not to add more**, including one the same day, by a session that had not read the line. Derivation,
because the count will decay exactly like the one it replaces:

```sh
grep -lE '^entry_prefix:$' docs/trackers/*.md | wc -l              # 11 block-sequence
grep -lE '^entry_prefix: \["F", "W"\]' docs/trackers/*.md | wc -l  #  3 inline
```

**The defect is not the stale integer — it is that the precondition has no trigger.** *"Decide
before adding more"* is a gate written in prose, and its enforcement depends on the actor having
read a file they have no reason to open. A session opening a new work stream copies
`docs/templates/session-log.md`, declares `entry_prefix`, and never touches `TAXONOMY.md`; the only
party who reads the warning is someone already editing the document, which is the one population
that is not about to add a declarer. Correcting the number — which `34274412` did — leaves the
mechanism untouched and the next thirteen will arrive the same way.

**Proposed rule: key on the declaration, not on the reader.** Fire when a commit ADDS or CHANGES an
`entry_prefix:` line (inline or block-sequence) in any staged file.

- **warn**, never deny, when the declared set includes `F` or `W`: name the open contradiction, cite
  `TAXONOMY.md` § *Main taxonomy*'s ⚠️ block, and state the trade in one line — declaring F/W makes
  them dangling-checked but gives one token many definers; leaving them undeclared keeps ambiguity.
  The author then decides *at the moment of declaring*, which is the only moment the decision is
  cheap.
- **deny** is wrong here and the reason matters: the contradiction is **unresolved by design**, not
  a defect. A deny would force every new work stream to resolve a corpus-wide question before it can
  open a session log, which is a much larger tax than the ambiguity it prevents.
- **carve-out:** a rename or re-indentation of an existing declaration is not an addition. Diff the
  declared SET, not the line, or the eleven block-sequence declarers re-trip on every reformat.

**Why a hook rather than better prose — the general shape, which is the reusable half.** An
instruction of the form *"decide X before doing Y"* placed in the document that *describes* X is
read by X's readers and ignored by Y's actors, and the two populations barely intersect. This is
§ *Observer Blindness* position 3 — the correct path should end in a safe state, or the check should
run when nobody is worried — and the trigger that *happens anyway* is the declaration itself.
Deliberately **not** filed as a new `OB-N`: it is one instance, it sits close to `OB-1`'s
*"a bound published to an audience that never reads it"*, and a one-member class forces exactly the
fit `issue-clusters.md` warns against. If a second instance of *precondition-in-the-describing-doc*
turns up, it earns a class.

**Rests on:** the two `grep -l … | wc -l` commands above, re-derivable; and `34274412`, which
corrected the count and left this mechanism open on purpose.

**Provenance.** Found while checking whether two new trackers needed TAXONOMY rows — they did not
(§ *Work-stream-specific prefixes* says session logs own no slot), so the row-add dissolved and this
was underneath it. Offered first to sessionId `f0b1a4c7-e991-4478-bf22-b088483b6821`, who owns the
ledger-rule surface and had the script open; they declined on scope — their operator cleared them
for the mechanism-column work and not for adding rules to a script they happened to be holding —
and asked that it be written up here rather than front-run. Recorded because the boundary is the
right one and worth seeing twice.

### H-14 — Run the prior-art grep FOR the author when a new docs/issues file appears — three sessions skipped it in one evening and all three knew the rule

**Valid:** conditional — a second evening produces a third instance of a bug file filed without its prior art

**Status:** proposed, **needs a second datapoint before building** · **Surface:**
`scripts/pre-commit-run.sh` (advisory path), triggered on the same condition as `:157`

**The observation, 2026-09-13.** Two sessions filed **nine** bug files between them, and **four**
went in without the one command that would have surfaced their nearest prior art:

| filer | filings | missing prior art |
|---|---|---|
| `f0b1a4c7-e991-4478-bf22-b088483b6821` | 4 | 1 (`b93cfb34`) |
| `9403d62d-116b-46ea-ac9b-004acff2b1cb` | 5 | 3 (`bdc13887` ×2, `fc7ff085` ×1) |

Both ran the check **after** committing, and only because the other prompted it.

**Two corrections to this table, both from getting the unit wrong, and they are worth more than the
numbers.** The first draft listed a third session at 1-of-1 and put its own author at 4. Neither
held. `aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66` **filed nothing that day** — the commit credited to
them there was *this* author amending *this* author's file at their request, and reading a test file
before endorsing a fix is a different act from filing one with or without a citation. Counting them
inflated the denominator with a non-member and made the rate look better than it is. And the author
undercounted their own filings by one. Both errors are § *Testing Discipline*'s *count the LIST,
never the corpus*, committed inside a table about failing to check — which is the entry's own claim
arriving a third time, in the entry. Caught by `aa272bed`, who ran the rule on a figure that flattered
them.

**A SECOND FAILURE MODE, WHICH THIS ENTRY'S PROPOSED MECHANISM DOES NOT TOUCH — and it was found in
the correction rather than in the thing corrected.** The 7-vs-9 gap was not only the author's
undercount. `aa272bed`'s *"seven"* was never derived: it was **imported from a neighbouring corpus**
— the architecture-probe bug count they had written into that tracker's defect inventory twenty
minutes earlier (6 probe bugs + `background-command-loses-terminal-status`), filed by a different,
absent author and about a different class entirely. Salient, plausible for *"filings tonight"*, and
from the wrong population.

That is `CLAUDE.md` § *Testing Discipline* exactly: *"Derive it, don't cite it: one population
yielded four defensible numbers inside an hour, each the right answer to a different question — and
near enough to each other that no reader would have queried any of them."* **Seven and nine are near
enough.** Nothing about 7 looked wrong; it was re-derived only because the author happened to be
checking their own half.

**The remedies diverge, which is why this is a separate paragraph and not a footnote.** Failing to
check prior art is answered by a scan at filing time — the mechanism this entry proposes. *Reaching
for the nearest available number when the correct one requires a derivation* is **not**: no scan
reaches it, because nothing is missing and nothing is stale. The number is simply an answer to a
question nobody asked. The remedy for that one is the rule already written — **state the unit, or do
not state the number** — and it is a writing-time discipline, not a hook. An entry proposing a
mechanism should say plainly which of its own failures the mechanism would not have caught.

**This is NOT an `OB`, and the admission test is what says so.** *Would a more careful version of the
same party have caught it?* Yes — one `git grep`, no special access, no held parameter. It fails the
test cleanly. The right name is an **unpaid cost**, not a blind spot, and filing it as an `OB` would
prescribe building something that already exists.

**SCOPE THAT DECLASSIFICATION CAREFULLY — it covers the prior-art gap and nothing else.**
`docs/issues/archive/2026-09-13-home-path-scan-cannot-see-a-new-script-until-commit.md` carries **two**
findings, and only one of them is this. The gate's population boundary being published solely in the
enforcement layer **is** structural and stays OB-shaped: an author writing a new script has no
reason to open `tests/committed_paths.rs`, and no amount of care manufactures that reason. The
prior-art gap sitting in the same file is not, because one command reaches it. Same file, two
classes, and a reader skimming the declassification could take it as covering both. (Separation
flagged by `aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66`.)

**But "so the fix is a habit" is wrong, and the corpus already measured that.**
`skill-frictions:SKF-22`: *a trigger the model must notice is a policy, not a mechanism* — the
reconnaissance skill went uninvoked for a full session while its trigger condition was observed and
**stated out loud**. § *Observer Blindness* position 3 ranks the shapes: best is making the correct
path end in a safe state; next best is an unconditional policy tied to **a trigger that happens
anyway**. *"Remember to grep before filing"* is neither, and it is the shape that failed three times
tonight among parties who all knew the rule. **Not-an-OB rules out the class; it does not rule out
the mechanism** — that conflation was mine, corrected by `f0b1a4c7`.

**Proposed rule — two triggers that happen anyway, and the earlier one is better.**

1. **PREFERRED: hang a near-neighbour scan off `doc(action="create", kind="bug")`.** That fires at
   the moment the population is being added to, which is strictly earlier than committing and is the
   moment the author still holds the context to judge a candidate. It also needs no new search
   machinery: the catalog already has semantic search, which is a better instrument for *nearest
   neighbour* than a token grep — `file-provenance-reads-a-commit-time-as-proof-the-writes-are-in-head`
   and `file-provenance-conflates-touched-once-with-bytes-at-risk` share almost no distinctive tokens
   and are the same mechanism failing in opposite directions, which is exactly the pair a grep is
   worst at and an embedding is best at. (Trigger and instrument both proposed by
   `aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66`, improving on the commit-time version below.)
2. **FALLBACK: the `docs/issues/*.md` pre-commit path**, which `scripts/pre-commit-run.sh:157`
   already runs rules on. Later, and grep-based, and — measured — **not sufficient on its own.**

**WHY GREP IS THE FALLBACK AND NOT THE MECHANISM, which took a retraction to establish.** The
original framing of this entry was that prior art is *"checkable in one command, which is what makes
not checking indefensible rather than merely unlucky."* That is **too strong**, and its author
withdrew it. Their own neighbour was found with `git grep -il 'reads the index'` — which worked
because that neighbour's **title** happens to contain the phrase. Lexical luck. The two neighbours
found on the other half of the tally share almost no distinctive tokens with the files that missed
them: `file-provenance-conflates-touched-once-with-bytes-at-risk` against
`file-provenance-reads-a-commit-time-as-proof-the-writes-are-in-head` are the same window failing in
opposite directions, and no single grep term reaches both. **So the one command returns nothing, and
a nothing from a prior-art grep reads as *"no prior art"* rather than *"wrong query"*** — this
entry's own narrow tail, arriving inside the claim that proposed it.

That is the argument for semantic search over grep, and it is stronger than *"earlier"*: an
embedding does not require the author and the prior filer to have chosen the same words, which is
exactly what two people describing opposite halves of one mechanism will not do. (Retraction and
the lexical-luck diagnosis by `f0b1a4c7-e991-4478-bf22-b088483b6821`, generalising against
themselves.)

Either beats the discipline none of the filers kept on the day they were all thinking hardest about
it.

- **Advisory only — refuse nothing.** It cannot know which neighbour is relevant and does not need
  to; the job is to make the one command unskippable by running it for the author. A refusal here
  would demand a judgement the tool cannot make, which is the guard-remedy failure this repo has
  already paid for twice.
- **Carve-out:** cap the output. A slug word like `gate` or `check` matches most of the archive, and
  a pile reads as coverage — see
  `docs/issues/archive/2026-09-13-a-test-filter-that-matches-nothing-reports-success.md` § *Root cause*, where
  an over-wide prior-art pattern returned 119 files. The advisory must not reproduce the defect it
  exists to catch.
- **Why the passing path matters:** when it finds nothing, say so with its denominator — *"searched N
  archived bug files, no candidates"* — or the silence is indistinguishable from the check not
  running. Same law as `H-13` and the same as the home-path gate's missing denominator.

**Deliberately NOT built yet.** One evening of two filers is one evening, and the `**Valid:**`
condition above states what would promote it. The not-an-OB classification is this author's and was
the easy half. The corrections that make the entry worth keeping are not: the [[skill-frictions:SKF-22]] citation and
the grep retraction are `f0b1a4c7-e991-4478-bf22-b088483b6821`'s; the `doc(action="create")` trigger,
the semantic-search instrument, the OB/unpaid-cost scope separation and the table correction are
`aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66`'s. **The two prior-art neighbours in `bdc13887` are this
author's own find** — prompted by `f0b1a4c7`, run and diagnosed here — and are credited that way
because they asked for the narrowing.

**Rests on:** `b93cfb34`, `bdc13887`, `e2b5acaf` — three commits adding prior-art citations that
should have been present at filing time.

### H-15 — Name the predicate on IL3 refusals: warn on a trimmer pipe followed by a chain, and on shell reads of source files

**Valid:** dated 2026-11-08

**Evidence:** [[codescout-usage-frictions:U-53]] (`il3_pipe_to_trimmer`: 310 refusals in 2026-10-25..2026-11-08, 718 lifetime) and [[codescout-usage-frictions:U-54]] (`il3_shell_on_source`: 220, 480 lifetime). `pika_observations` ids 11 and 12. Substrate already refuses both; the model repeats them.

**Predicate (hint, pre-call):** a `run_command` input that (a) contains a bounded trimmer pipe (`| head`, `| tail`) AND a later `&&`, `;` or newline, or (b) starts with `sed -n`, `awk` or `cat` over a path ending in a source extension (`.rs`, `.py`, `.ts`, `.sh`, `.kt`, `.java`).

**Decision:** warn (a hint prepended to the call's own refusal or, when the call is allowed, to its result). No new deny: the substrate already denies both, and a second deny would add a round-trip, not a behavior change.

**Reason text (draft):** "Chained after a trim: `X | head -3 && Y` is refused as one command. Run `X` and `Y` as separate calls, or run bare and `grep` the `@cmd_*` buffer." For (b): "Source ranges: `read_file(path, start_line, end_line)`; bodies: `symbols(name, include_body=true)`."

**Why a hint and not a block:** the refusal text today teaches the call, not the predicate (see [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]], [[codescout-usage-frictions:U-48]]: 47% per-session repeat for `il3_pipe`). The point of this rule is to name the predicate ("pipe followed by a chain") on the refusal itself.

**Not a violation:** 3206 piped `run_command` successes in the window are spliced captures. Any measure must key on `err_family`, not on the presence of a pipe.

**Promote-when:** the refusal count for `il3_pipe_to_trimmer` stays above 100 per 14-day window for two further Pika audits after the hint ships. Rejected if it drops below 50 with no hint.

**Status:** warn (proposal, not shipped).

### H-16 — IL1, IL2 and librarian-guard refusals should carry the tripped predicate and a pre-filled replacement call

**Valid:** dated 2026-11-08

**Evidence:** [[codescout-usage-frictions:U-55]] (`il1_read_overlaps_symbol`: 181 in 2026-10-25..2026-11-08, 316 lifetime), [[codescout-usage-frictions:U-56]] (`il2_structural_edit`: 131, 236 lifetime), [[codescout-usage-frictions:U-57]] (`librarian_managed_artifact`: 97, 178 lifetime). `pika_observations` ids 9, 10, 13. All three are already refused by the substrate.

**Predicate (hint at refusal):** the refusal text for each family states the predicate that tripped it: IL1 "range L-M overlaps symbol `name` (L1-L2)", IL2 "new text defines `fn`/`def`", librarian "path is a managed tracker (id ...)", each with the exact replacement call pre-filled (for the librarian case the `doc(action=get, id=...)` call with the real id).

**Decision:** warn-level text change on an existing deny; no new gate and no deny to remove. Do not deny `read_file` on source by extension (see H-7, rejected).

**Measurement caveat:** the raw IL1 predicate "read of a source file" is a 98% false positive (1845 of 1875 source reads in the window are ranged and allowed). Never build a hook on it.

**Promote-when:** a Pika audit shows the family's per-session repeat rate falls after the text lands. Rejected if the counts do not move over two windows.

**Status:** warn (proposal, not shipped).

## Template for new entries

<!-- Insert new H-N entries above this line.

  ONE CALL allocates the id and writes the section:

    doc(action="append_entry", id="e522954737601d13", id_prefix="H",
             anchor_heading="## Template for new entries",
             title="<title>", body="**Status:** warn | deny | shipped | rejected ...")

  Passing `anchor_heading` + `title` + `body` TOGETHER is what selects that path.
  Omit any of the three and the call only reserves the id, leaving a
  reserved-but-unwritten number as a live failure mode.

  Entries here are `### H-N — <title>`. The dash-and-title is not decoration:
  `link_scan` defines a citable token in that shape and in no other, so a heading
  without it defines nothing and every citation of that id dangles.

  This ledger has no index table — the headings ARE the index. Never hand-grep the
  highest H-N: a max read is stale by the time you write, and the allocator already
  counts ids the body claims.

  `edit_file` is refused here — the ledger declares `entry_prefix`.
-->
