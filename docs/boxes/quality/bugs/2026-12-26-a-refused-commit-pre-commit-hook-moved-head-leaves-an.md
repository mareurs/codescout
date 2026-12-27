---
kind: entry
status: fixed
title: A refused commit (pre-commit hook, moved HEAD) leaves an automatically promoted entry outside git with its scratch source closed
closed: 2026-12-27
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
- '2026-12-27 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-27
---

**Summary:** the automatic promotion of a bare `codescout box` files the entry, marks the scratch entry `promoted`, and only then commits. When git refuses the commit, the entry is an untracked file, the source is terminal, and nothing retries. The line still says `promoted 1, left open 0`.

**Measured (2026-12-26, binary of `feat/promote-ruling` at `cc8649b69`, throwaway repository):** ledger committed, a pre-commit hook that refuses. Stderr: `not committed: git commit refused: pre-commit hook`; source `promoted`; the clone held nothing.

**By reading, not run:** a HEAD that moves during the commit and a drift guard that starts to refuse after it was asked end the same way. A write lock held by another process is safe: the step stops before it files.

**Why it matters:** claude-plugins has a pre-commit guard that refuses text with a private word. A refused promotion there is the case where the entry must not be lost and must not look committed.

**Sibling:** [[2026-12-26-the-root-view-marks-a-scratch-entry-promoted-although-its]] (the ledger readme is not in git); its fix asks before it files, which cannot foresee a refusal of the commit itself.

**Fix (proposal):** in the automatic step mark the source only after the commit held the file; `filed_before` already finds the filed entry at the next view, and since `cc8649b69` it closes the source only when git holds it. The line then names the refusal.

**Test to add:** a refusing pre-commit hook: the source stays open; hook removed and the file committed: the next view closes the source and files no second entry.

## Now

Fixed in `d42d31e8b` and `55d735b86` (merged into `experiments` at `956f3077b`).

- Split `Scratch::file_in_target` out of `Scratch::promote_entry` so automatic promotion (`PromoteStep::promote_one`) checks `uncommitted_after_add` before calling `mark_promoted`, leaving the scratch source `open` and reporting the refusal cause when git refuses the commit (pre-commit hook, moved `HEAD`, drift guard, or failed batch recording).
- Unified the post-filing settledness check (`entry_unsettled` / `unsettled_for_entry` + `covered_by_batch_record`) across `filed_before`, `settled`, and `uncommitted_after_add`, so a refused batched target stays open even when viewed next by a session (fixing both `new-entries` and `batched` targets), and filtered `landed` by `entry_kinds`.
- Verified: `448/448` targeted lib tests (`cli::boxes::scratch`, `open`, `promote`, `commit`, `flush`, `pending`), `18/18` `cli_box_scratch` (including live binary refusing pre-commit hook test), `cargo clippy --lib --bins` and `--no-default-features --lib --bins` (0 warnings), `rustfmt --check` clean.

## Fix provenance

- **SHA:** `d42d31e8b1c00421ef526150897db3895f9076e7` (`experiments`)
- **patch-id:** `926363f8dd0c6de5c37b1504eeba0de2c7e33e00`
- **SHA:** `55d735b867ee416d3f1759f2f7f31870c89ec086` (`experiments`)
- **patch-id:** `568e58ccf82802cd486b258b3d4e2fee8a374002`
