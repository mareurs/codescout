# Audit Doc Refs

`librarian(action="audit_doc_refs", …)` scans markdown files for stale code
references and returns the findings. It writes no tracker.

## When to use

Manual cadence in v1 — run when a doc-heavy PR is about to merge or when you
suspect drift. No CI integration; the `fail_on` flag is present for downstream
repos that wire their own gates.

## What it scans

Only inside code-spans (`` `…` ``), fenced blocks (` ``` `), and link targets
(`[label](target)`). Plain prose is never parsed.

## Reference kinds

<!-- audit-doc-refs:ignore — the Example column shows one specimen ref per kind. They
     are illustrations of syntax, not citations; the audit was reporting its own
     documentation as drift. -->

| ref_kind | Pattern | Example |
|---|---|---|
| `file_path` | extension-bearing path, no `:` | `` `src/mrv/chat_app.py` `` |
| `file_line` | path with `:NN` suffix | `` `scripts/eval.py:807` `` |
| `file_symbol` | path with `:Class/method` or `:fn` | `` `src/cli.py:cmd_generate` `` |
| `module_path` | dotted ident in code span only (≥1 dot, lowercase) | `` `report.chat_app` `` |
| `link` | URL position in `[…](…)` | `[foo](src/foo.py)` |

## Verdicts

| Verdict | Meaning | Default severity |
|---|---|---|
| `resolved` | Reference matches the cited path or symbol | low |
| `resolved_basename` | A basename identifies a single matching file | low |
| `missing` | File path does not exist | high |
| `file_missing` | Path component of a symbol reference is missing | high |
| `symbol_missing` | The language server answered and the cited symbol is absent | med |
| `line_oob` | Cited line is past the end of the file | med |
| `anchor_missing` | Cited heading is missing from the target document | med |
| `ambiguous_basename` | More than one file matches the basename | med |
| `unknown` | The audit could not resolve the reference conclusively | low |
| `legacy_id` | A document citation uses a legacy artifact ID | low |
| `external` | HTTP or HTTPS link | low |

`--fail-on high` gates missing-file findings that stay at `high` after severity adjustments.
Use `--fail-on med` to gate on `symbol_missing` findings at their default severity.

## Severity drops

| Location | Drop | Why |
|---|---|---|
| An `archive` path segment or a filename ending in `.archive.md` | one level | Archives describe past states |
| Memory files | two levels | Memories record what was known at the time |
| `docs/issues/` in the path | one level | Issue trackers document historical state |
| Dated records such as `docs/reviews/**` and `docs/review-*.md` | one level | The record describes the tree at the time of writing |

Memory globs:
- `.buddy/memory/**`
- `**/.buddy/memory/**`
- `**/buddy/memory/**`
- `**/projects/**/memory/**`

Use each finding's `severity_reason` to see which adjustment applied.

## Suppression

Accept known findings in a baseline file with the CLI's `--baseline <file>` (`--write-baseline`
writes it): `--fail-on` then trips only on a finding the file does not hold. The file must be
inside the project: a path that leaves it, runs through a link out of it, or is itself a link is
refused. Writing the baseline takes the project write lock; a run that only reads takes none.

## v1 limitations

- **Incomplete language-server coverage.** A symbol check can return `unknown` when the
  server is unavailable, exceeds the time budget, or its index is behind the source.
  Check `scan_meta.degraded_causes` for the reason.
- **Absolute Unix paths in code spans.** Paths such as `/mcp`, `/proc/...`, and `/tmp/...`
  can produce `missing` findings. Use a baseline for accepted findings.
- **50 findings inline.** When findings span several files, use `overflow.by_file` to choose
  files and `paths` to narrow the next audit. When all findings come from one file, the
  response points to the source document for inspection.

## Example

```jsonc
librarian({
  "action": "audit_doc_refs",
  "scope": "project",
  "paths": ["docs/**/*.md", "CLAUDE.md"],
  "fail_on": "never"
})
```

Default behavior: scans `docs/**/*.md`, `CLAUDE.md`, `**/CLAUDE.md`,
`**/README.md` (`audit_doc_refs::DEFAULT_AUDIT_GLOBS`). `fail_on=never` keeps the action
diagnostic (exit 0); set `fail_on=high` to exit nonzero on any high-severity
non-resolved finding.
