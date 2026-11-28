---
kind: entry
status: retired
title: Does a librarian artifact carry a second, inert frontmatter block?
tags:
- probe
closed: 2026-11-26
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 retired created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- catalog-health
---
<!-- audit-doc-refs:ignore-refs `scripts/probe-double-frontmatter.py` — a script that is no longer in the tree -->

**Measures:** Librarian artifacts carrying a **second, inert** frontmatter block below the catalog's — the shape you get when a caller puts `---` at the top of `body`, which `doc(create)` then writes *underneath* the frontmatter it generates itself

**Run (retired):** `scripts/probe-double-frontmatter.py [--diff] [--apply]` — exits 1 when it finds any, so it is gate-shaped

**Know before you run it:** **Position is not the test, and a position-only rewrite of this probe will damage files.** `---` is both a frontmatter delimiter and a horizontal rule, so "a second `---` pair below the first" equally describes an ordinary callout fenced by two hrules; the accept test is that the block's interior parses as a YAML **mapping**. Measured 2026-09-02 over this repo: position-only returned 9, the content test rejected 1 of them (`…2026-08-31-nested-hook-state-dirs…`, a `>` blockquote between two rules) — an 11% false-positive rate whose every member the repair would have mangled. Two scope bounds: it reads `git ls-files`, so a peer's **untracked** in-flight bug file is invisible; and `--apply` deliberately does not move keys into the surviving frontmatter, because a frontmatter write that bypasses the catalog does not reach it ([[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]]) — it prints LIFT / CONFLICT / EMPTY and you re-add the LIFT set via `doc(action="update", patch={"extra": {…}})`. New corruption can no longer arrive through the librarian (`reject_body_leading_frontmatter`, guarded at both the `create` and `update` seams), so a non-zero result now means a **direct disk write**, not a tool bug. Baseline 2026-09-02: 8 found, 8 repaired, **0 remaining**

**Retired 2026-11-27:** run that day, the script found 0 files with a second frontmatter block. `reject_body_leading_frontmatter` in `src/librarian/tools/create.rs` refuses a body that starts with `---`, and both `create` and `update` call it, so new copies cannot arrive through the librarian. The script also needs PyYAML, which the `codescout py` environment does not have.

**Script:** `scripts/probe-double-frontmatter.py`, removed from the tree in the commit that files this entry. Recover it with `git log --all -- scripts/probe-double-frontmatter.py`.
