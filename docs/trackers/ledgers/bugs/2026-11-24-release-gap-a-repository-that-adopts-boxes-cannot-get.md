---
kind: entry
status: open
title: 'Release gap: a repository that adopts boxes cannot get .codescout/harness.md, nothing ships it and codescout box reports it missing'
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:9b880af2-23db-4b95-9e16-ebb0c6f8d466'
severity: medium
status_since: 2026-11-24
---

**Summary:** `codescout box` prints `The root index .codescout/harness.md is missing.` in every repository that starts to use boxes, and nothing in codescout creates or ships that file. The only source is the copy committed in the codescout repository. Release and deployment gap; it affects each repository that adopts boxes (found in claude-plugins, 2026-11-24).

**Symptom:** in `/home/marius/work/claude/claude-plugins`, which already had two boxes (`frictions`, `recon`): `codescout box` printed `The root index .codescout/harness.md is missing.` then `runtime: none; make it with: codescout box new runtime --title Runtime`. `codescout box check` printed `NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime`. The hint names the `runtime` ledger and says nothing about where the index comes from.

**Reproduction:** codescout 0.15.0 built at `b009f12480f27a59a1be58a6c3f6fc38db688e85` (branch `experiments`). `git init` a new directory, make one commit, run `codescout box`: the second line of the output is `The root index .codescout/harness.md is missing.` I could not test `codescout box new runtime` in that directory: it refused with `refusing to write an artifact rooted under the system temp dir`. So whether `box new runtime` writes the index is unverified.

**Root cause:** `src/cli/boxes/open.rs:31` defines `pub const ROOT_INDEX: &str = ".codescout/harness.md";`. A grep for `harness.md` over `src` and `tests` finds three files (`open.rs`, `core.rs`, `mod.rs`). They read the file, report it missing (the test at `mod.rs:1525` pins the text), or write it into a test fixture. None writes it for a user. `codescout box new` offers three templates (`issues`, `runtime`, `worklog`) and none is an index. `src/cli/boxes/core.rs:308` reads the codescout repository's own committed copy as the source of truth for the list of core verbs. So the file is a hand-written document that only this repository carries. A second gap: a repository whose `.gitignore` ignores `.codescout/*` (claude-plugins does, at line 17) must whitelist the file, or the copy stays untracked.

**Evidence:** `codescout box` and `codescout box check` in claude-plugins before the copy; the grep above. The copy in claude-plugins is the 12,529-byte file, committed as `1d5398e`. It names codescout-only things: `src/cli/boxes/commit.rs`, `tests/test_box_ve…`, "this repository has none today" for `py/requirements.txt`, and a list of committed files that claude-plugins does not have.

**Fix:** not made. Options for the owner: (1) a built-in template that `codescout box new` or onboarding writes, with the codescout-only lines generalised; (2) the binary embeds a generic index text and `codescout box` falls back to it when the repository has none; (3) at least make the "missing" line say where the file comes from. Whichever is chosen, tell the user about the `.gitignore` whitelist.

**Tests added:** none.

**Resume:** pick one option, then add a test that `codescout box` in a repository with boxes and no index does not report it missing.
