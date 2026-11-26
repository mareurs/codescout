---
kind: entry
status: fixed
title: The issues template tells an agent to leave the body empty on `box add`, and `box add` refuses an empty body
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-11-25 open -> fixed codescout:e92f6828-30de-424b-8042-683a37e13e68'
status_since: 2026-11-25
---

**Summary:** the readme of the `issues` template (section "How to add") says: "Run `codescout box <key> add --title "..."` and leave the body empty: the entry takes the skeleton below." The CLI refuses exactly that call. Every box made from `issues` (the `bugs` box of a repository) carries the sentence, and so does the claude-plugins box `prompt-hamsa`, whose template was written after it.

**Symptom:** `codescout box bugs add --title "probe: empty body"` and `codescout box prompt-hamsa add --title "..."` both exit with `NOT DONE — `body` is missing or empty; it must be a non-empty string`, and write nothing. Measured 2026-11-25 on `experiments` (codescout `caaf64f52` and later), in claude-plugins.

**Reproduction:** in any repository with a box made from `issues`, run `codescout box <key> add --title "x"` with no `--text body -` and no JSON.

**Root cause:** two code paths disagree. `src/cli/boxes/write.rs:556-557` parses the add arguments and makes `body` required (`text("body")?.ok_or_else(... "`body` is missing or empty" ...)`). `src/librarian/lifecycle/write.rs:812-817` would fill a blank body from `## Entry template` (`.filter(|body| !body.trim().is_empty()).or(template)`), but the CLI refuses before it gets there. So the template skeleton is reachable only through a path that gives a body of its own, and the readme text describes the second path as if it were the first.

**Fix (one of two, decide):**
1. Make `body` optional in `write.rs` and let `lifecycle::write` apply the template. Then the readme sentence is true and a one-line `add` works.
2. Keep `body` required, and change the sentence in `src/cli/boxes/templates/issues/readme.md` (and the same text in the `bugs` box of each repository) to say how to give the skeleton: `--text body -` with the fields of the entry template on stdin.

The agent-facing text of a box and its refusals must agree (IRON LAW 5 of claude-plugins: a refusal names the fix; here the readme promised a call that the refusal then rejects). Option 1 is the lenient one, and it matches the sentence that agents already read.

**Tests added:** none yet. A test should run `box add` with a title and no body against a box made from `issues`, and expect either an entry with the skeleton (option 1) or a refusal whose text names `--text body -` (option 2).

**Found by:** a live audit of the prompt-hamsa skill after its release (buddy 0.12.3); the claude-plugins skill and template had copied the sentence and are fixed there (`40c87e1`).

**Follow-up:** a box without an `## Entry template` took a title-only `add` as an empty entry and filed it with exit 0. `add` now refuses it before writing and says to give the body with `--text body -`. Test: an_add_with_no_body_in_a_box_without_a_template_is_refused_and_writes_nothing. Fix: 1eeecadbb.

## Closed

Fixed with option 1: a missing `body` is no longer refused; the lifecycle writer fills the `## Entry template` skeleton. An explicitly blank body is still refused. Test: an_add_with_a_title_and_no_body_files_the_entry_template.

## Fix provenance

- **SHA:** `74630008b687bd2884901e4e3ee4fce96a454759` (`experiments`)
- **patch-id:** `28c95fb9d4a1e0527dca1339b763bd4e2cbcc73f`
