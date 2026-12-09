---
kind: entry
status: landed
title: 'Audit classifier: reader-side / placeholder path FP class'
closed: 2026-11-28
created: 2026-05-23
entry_kind: hookify
status_since: 2026-05-24
archived: 2026-11-28
---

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
  - The hi-sev count from agent docs blocks [[codescout-pika:H-5]]'s deny-stage promotion in practice (i.e. clean CI is otherwise within reach but agent-doc FPs are the residual).

**Status:** **shipped — 2026-05-24.**

- **(A) Placeholder prefix reject** — **shipped** codescout:faa77dd7. Catches `path/to/X` placeholders in `looks_like_path`. Dropped ~5 placeholder FPs.
- **(C) Default scope exclusion** — **shipped** codescout:9fa04f0b. New constant `DEFAULT_AUDIT_EXCLUDES = ["docs/agents/**"]` applied only when `args.paths` is None. Explicit `paths` argument bypasses the exclusion so callers can audit the subtree on demand. Tests: `default_scan_excludes_docs_agents` + `explicit_paths_override_default_exclude`. Dropped ~29 hi-sev refs.
- **(B) Per-doc frontmatter opt-out** — **not shipped, deferred indefinitely.** Cleaner per-doc design but (C) was sufficient: with `docs/agents/**` excluded by default, the only place the reader-side FP class would resurface is a new sibling directory of agent docs (e.g. `docs/integrations/`). At that point either extend the exclude constant or reconsider (B).

**Adjacent discoveries during the [[codescout-usage-frictions-2026-q2:U-17]] triage that landed in their own commits:**
- **Class B resolver fix** (codescout:68840b4b) — was NOT in the original [[codescout-pika:H-6]] scope. Surfaced during the docs/agents FP categorization: 8 of the 40 hi-sev refs were `../manual/...` cross-doc links that the resolver was joining to repo_root instead of `md_file.parent()`. Real audit bug; benefits the whole project. Tests: `resolver_link_with_dot_dot_resolves_relative_to_md_file_parent` + 2 siblings.
- **docs/agents/*.md content refresh** (codescout:01ec2890) — stale tool-name references (`list_symbols` × 5, `find_symbol` × 3, `search_pattern`, `find_file`) and an incorrect multi-project workspace.toml example. These would have been silent drift if the audit FPs had stayed in the way.

**Notes:**
- This is the third FP class identified in the audit. First two ([[codescout-usage-frictions-2026-q2:U-15]]: Rust `::` separator + git refs) shipped 61bc678b. Pattern is clear: classifier needs an extensible reject mechanism. Could justify a refactor into a single `REJECT_PREFIXES: &[&str]` constant + iter check; not done now to minimize blast radius.
- The classifier-can't-model-intent diagnosis is the **persistent** root cause. Each FP class is a symptom; the deeper question is whether `audit_doc_refs` should ever resolve paths it didn't explicitly recognize as local-intent. An "allowlist" approach (only resolve paths matching `^(src|docs|tests|scripts|target|Cargo)/`) would invert the current default — would need its own design call.
