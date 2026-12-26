---
kind: entry
status: fixed-verified
title: codescout box scratch edit refuses --title, --anchor and --text body in one call, though its help line lists them together
closed: 2026-12-26
created: 2026-12-25
entry_kind: friction
log:
- '2026-12-25 inbox created codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-26 inbox -> fixing codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 fixing -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-26
---

**Tool:** `codescout box scratch edit`.
**What happened (2026-12-26):** `scratch edit <entry> --title T --anchor A --text body -` answered `NOT DONE — --title changes the frontmatter and --old/--new/--text body change the body; give one kind of change per call`. The usage line of `scratch help` lists the flags side by side with no such limit. The next command of the same script, `scratch promote`, then published the entry with its old text.
**Cost:** two more calls to correct the promoted entry.
**Fix idea:** apply both changes in one write, or state the limit in the usage line of `scratch help`.

**Fixed on `experiments` (2026-12-26, `cec9443be`..`60d1b7e37`, merged `34faeaa2c`, Claude Opus approved):** `scratch edit` now applies frontmatter (`--title`), body (`--text body` or `--old`/`--new`), and anchor/relation flags (`--anchor`, `--unanchor`, `--rel`, `--unrel`) atomically in one call, syncs `overlay.db`, emits direction- and token-preserving `note:` lines for dropped links and unmatched removals, and documents all flags in usage text (116 `cli::boxes::scratch::` tests passed). Live-verified on installed release binary `7c8af5d48` (2026-12-26): replayed `codescout box scratch edit <key> --title ... --anchor src/cli/boxes/scratch.rs --rel relates_to=... --text body -` in a single call; verified atomic rejection on invalid relation (zero partial write), atomic combined update (title, body, anchor, normalized relation + `note:` line), and clean `scratch close` + `scratch end`.

**Promoted from:** scratch box of session d7bb952c-854e-4a61-8f9d-89bcca1a06b1, entry 2026-12-25-codescout-box-scratch-edit-refuses-title-anchor-and-text
