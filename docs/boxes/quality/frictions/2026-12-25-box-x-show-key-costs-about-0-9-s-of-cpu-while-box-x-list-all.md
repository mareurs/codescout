---
kind: entry
status: fixing
title: box X show KEY costs about 0.9 s of CPU, while box X list --all --full with every body costs about 0.1 s
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:fa612236-1abb-479c-8c03-015abbe31113'
- '2026-12-26 inbox -> fixing codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: fa612236-1abb-479c-8c03-015abbe31113
severity: low
status_since: 2026-12-26
tool: run_command
---

**Measured 2026-12-26, warm, in a repository with 39 collections and about 930 live entries (user + sys CPU):**

- `codescout box <collection> show <key> --json`: 0.90 to 0.95 s, three runs in a row, for a 4 KB answer. (On `12361e5cb` in codescout: 778 ms wall / 735 ms CPU vs 157 ms wall / 167 ms CPU for `list --all --full --json` of 2.18 MB.)
- `codescout box <collection> list --all --full --json` on the same collection: 0.12 s for 724 KB with every body.
- `codescout box --json`: 1.3 to 1.7 s. `codescout box find <word> --all --json`: 0.6 to 1.2 s.

**Why it matters:** a program that reads entries one by one pays about 8 times the price of the whole collection for each entry.

**Fixed on `experiments` (2026-12-26, `cec9443be`..`02938ffa7`, merged `34faeaa2c`, Claude Opus approved):** `show` now uses a local index fast path (`LocalEntrySnapshot` + `load_for_entry_from_conn` + shared lazy `WorktreeHasher` + single shared `RepoGraph`/`IndexReads` + unified `assemble_show_edges`), avoiding repo-wide KG hydration, 6 transitive Datalog closures, and `git ls-files` over 5,700+ markdown files (140 `cli::boxes::read::` + `read_door` tests passed with full parity against fallback). Ready for live timing and `fixed-verified` after the next release rebuild.
