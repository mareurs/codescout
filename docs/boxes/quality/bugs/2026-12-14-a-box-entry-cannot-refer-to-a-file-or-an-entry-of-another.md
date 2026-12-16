---
kind: entry
status: open
title: 'A box entry cannot refer to a file or an entry of another repository: an anchor outside the root is refused and a [[repo/key]] citation writes no edge'
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
severity: med
status_since: 2026-12-14
anchors:
- src/librarian/lifecycle/anchor/mod.rs#parse_target sha256:aec46e39786ca2dcd7f699d02fd746f1b16041f934bd242483246e759962324f
---

## Summary

A box entry cannot refer to a file or an entry of another repository. An anchor refuses any path outside the repository root. A cross-repo citation `[[repo/key]]` is recorded as an edge, but `box check` neither resolves nor reports it. Both walls block one plan: bring the skills of `claude-plugins` into this repository's `context-engineering/composition` box, so that a fragment is anchored at a skill file and a `Part of` line names its surface.

## Symptom

```
$ codescout box t/c add --title x --kind law --anchor ../b/SKILL.md --text body -
NOT DONE — anchor `../b/SKILL.md`: bad anchor target: `../b/SKILL.md` has a `..` component
$ codescout box t/c add --title x --kind law --anchor <abs path of a/../b/SKILL.md> --text body -
NOT DONE — anchor `…`: bad anchor target: `…`   # my probe path held `..` too; the plain absolute form is refused by the source line `is absolute; use a path relative to the project root` (read, not run)
$ codescout box t/c add --title citer --kind law --text body - <<< "see [[b/skill]]"
committed …: citer          # no warning
$ codescout box t/c check
no findings.                # the citation `[[b/skill]]` is neither resolved nor reported
```

## Reproduction

HEAD `aedbab9dd`, binary of the `experiments` checkout. Two git repos `a` and `b` in one scratch folder, a `laws` collection `t/c` in `a` (needs `/.codescout/derived.db*` in `.gitignore`), `b/SKILL.md` committed in `b`. The three calls above, run in `a`. An anchor `f.md` inside `a` works (control).

## Root cause

- `src/librarian/lifecycle/anchor/mod.rs` `parse_target`: refuses an absolute path and any `..` component. No syntax names a file of another repository. `PrepareError::Outside` (`anchor/prepare.rs`) says "anchor a file inside the repository".
- The form is parsed and recorded. The grammar parses `[[repo/key]]` and `[[repo/key:TOKEN]]` (`src/librarian/identity/grammar.rs`). The derived index writes a `cross_repo` edge for it (`src/librarian/derived/build.rs`, `edge_kind`), and `doctor` reads the indexes of the members of an umbrella. The old scanner `src/librarian/tools/link_scan/extract.rs` (`cross_repo_re`) handles only `<qualifier>:<TOKEN>` (for example `codescout:A-11`), so the repro above showed no finding.
- The gap: `box check` read no `[[repo/key]]` citation, and no repository was found by its declared name (`.codescout/repo.toml`), so a broken citation of another repository was neither resolved nor reported.

## Not verified

- Whether a composition `**Part of:** [[repo/key]]` line becomes a `part_of` edge. `check.py` reports a `requires` or `conflicts_with` target that is "no document"; it prints nothing for `part_of`.
- Whether a workspace that lists both repositories as projects changes the answer. The workspace here lists `codescout` and `codescout-embed` only.

## Suggested fix

**Decided 2026-12-15 (operator):** option (b) first, read-only.
- `[[repo/key]]` and `[[repo/key:TOKEN]]`: the index already writes the edge; `box check` resolves the citation in the named repository, read-only, and reports one whose repository, document or entry does not exist (storing a resolved edge is a non-goal of the spec). The operator wants entries, collections and boxes reachable: an entry by its key, a collection by its readme key (the path joined by `-`, nested ones included), a box by its folder key.
- A repository name (`.codescout/repo.toml`) resolves along the librarian's scope ladder: the members of the current umbrella first, then any checkout the scan (`identity/checkouts.rs`) finds by name. A linked worktree of the same repository resolves to its main checkout (today `../overseer` and `../overseer-oracle` both declare `overseer`). `overseer` is not a member of `codescout-ecosystem`.
- Read-only: a box verb never writes into another repository (the write-outside-root hold, T-45).
- Design of `docs/superpowers/specs/2026-12-15-cross-repo-citations-design.md`: `box check` opens the derived index of the other repository `immutable=1` (read-only: no file, lock, refresh or build there); it finds the repository by the `name` of its `.codescout/repo.toml` (umbrella members first, then the scan of the folders around the citing repository); a token resolves as at home (the document that holds the key, or any document whose `owner_key` is that key); a missing key or token in an index older than the target's `HEAD`, and a target that is not served, are notes (a note never changes the exit code); a missing key or token in an index at `HEAD`, an ambiguous key or token, and a repository found in no umbrella member and no scan folder are findings.
- Deferred: option (a), anchors on a file of another repository, and a CLI form to read another repository's boxes (`--repo <name>`, the `gh --repo` pattern).
- Starts after `2026-12-15-a-box-cannot-hold-a-folder-of-collections-an-address-has-one`, which fixes the key of a nested collection.

Options as filed: (a) an anchor form `<repo>:<path>` that resolves against a sibling repository root and hashes the file at that repository's HEAD; (b) resolve `[[repo/key]]` through the workspace projects and write a cross-repo edge, with a finding when the repository is unknown. Part (b) needs an owner decision on whether `box` may read a sibling repository.

## Why it matters

The plan to see every skill of `claude-plugins` next to the prompt text (one graph, one drift check) cannot start: a skill file cannot be anchored and a skill entry cannot be cited. The workaround is to copy the skills into this repository, which gives two sources of truth.
