---
kind: entry
status: open
title: 'Onboarding gap: a repository that adopts boxes gets no .codescout/harness.md and no root ledger; nothing ships or creates them, and codescout box reports both missing'
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:9b880af2-23db-4b95-9e16-ebb0c6f8d466'
- '2026-11-24 edited:title codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
severity: medium
status_since: 2026-11-24
---

**Summary:** `codescout box` prints `The root index .codescout/harness.md is missing.` in every repository that starts to use boxes, and nothing in codescout creates or ships that file. The only source is the copy committed in the codescout repository. Release and deployment gap; it affects each repository that adopts boxes (found in claude-plugins and again in mirela/backend-kotlin, 2026-11-24). Onboarding is where it belongs: it writes `.codescout/system-prompt.md` and nothing else of the box system.

**Symptom:** in `/home/marius/work/claude/claude-plugins`, which already had two boxes (`frictions`, `recon`): `codescout box` printed `The root index .codescout/harness.md is missing.` then `runtime: none; make it with: codescout box new runtime --title Runtime`. `codescout box check` printed `NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime`. The hint names the `runtime` ledger and says nothing about where the index comes from. The same two lines appeared in `/home/marius/work/mirela/backend-kotlin` (a repository with one box, `clients`, and a repository template `client-log`): `codescout box --project .` printed `The root index .codescout/harness.md is missing.` and `runtime: none`, and `codescout box --project . check` answered `NOT DONE — this repository has no root ledger`. So a repository that adopted boxes before the root ledger and the index existed has no path from there to a complete box system, and the old-folder migration of the same day (templates under `.codescout/box/`) did not touch that gap.

**Reproduction:** codescout 0.15.0 built at `b009f12480f27a59a1be58a6c3f6fc38db688e85` (branch `experiments`). `git init` a new directory, make one commit, run `codescout box`: the second line of the output is `The root index .codescout/harness.md is missing.` I could not test `codescout box new runtime` in that directory: it refused with `refusing to write an artifact rooted under the system temp dir`. Whether `box new runtime` writes the index: read on 2026-11-24, it does not. No code path of `box new` writes `.codescout/harness.md`; the three files that name it only read it or write it into a test fixture. The onboarding code (`src/tools/onboarding.rs`) writes `.codescout/system-prompt.md` only, and the onboarding prompt under `src/prompts` never mentions `codescout box`, `box new runtime` or the index (only the guides `librarian.md` and `tracker-conventions.md` do).

**Root cause:** `src/cli/boxes/open.rs:31` defines `pub const ROOT_INDEX: &str = ".codescout/harness.md";`. A grep for `harness.md` over `src` and `tests` finds three files (`open.rs`, `core.rs`, `mod.rs`). They read the file, report it missing (the test at `mod.rs:1525` pins the text), or write it into a test fixture. None writes it for a user. `codescout box new` offers three templates (`issues`, `runtime`, `worklog`) and none is an index. `src/cli/boxes/core.rs:308` reads the codescout repository's own committed copy as the source of truth for the list of core verbs. So the file is a hand-written document that only this repository carries. A second gap: a repository whose `.gitignore` ignores `.codescout/*` (claude-plugins does, at line 17) must whitelist the file, or the copy stays untracked.

**Evidence:** `codescout box` and `codescout box check` in claude-plugins before the copy; the grep above. The copy in claude-plugins is the 12,529-byte file, committed as `1d5398e`. It names codescout-only things: `src/cli/boxes/commit.rs`, `tests/test_box_ve…`, "this repository has none today" for `py/requirements.txt`, and a list of committed files that claude-plugins does not have.

**Fix:** not made. Options for the owner: (1) a built-in template that `codescout box new` or onboarding writes, with the codescout-only lines generalised; (2) the binary embeds a generic index text and `codescout box` falls back to it when the repository has none; (3) at least make the "missing" line say where the file comes from. Direction from the operator, 2026-11-24: the repository setup belongs in onboarding, not in a release step. Onboarding should leave a repository with a complete box system: the root index `.codescout/harness.md` (a generic text, with no codescout-only lines), the root ledger (`codescout box new runtime --title Runtime`), and, when `.gitignore` ignores `.codescout/*`, the whitelist line `!/.codescout/box/` (with `/.codescout/box/state/` ignored). `codescout box` in an onboarded repository must then report neither the index nor the root ledger as missing. Whichever option is chosen, tell the user about the `.gitignore` whitelist.

**Tests added:** none.

**Resume:** pick one option, then add a test that `codescout box` in a repository with boxes and no index does not report it missing.
