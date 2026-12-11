---
kind: entry
status: fixed-verified
title: 'Filing a bugs-box entry takes two steps, create then fill, and the fill step gives no working path: the new body has no headings and the text flag needs a JSON Pointer'
closed: 2026-12-11
created: 2026-11-22
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-22 inbox created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-12-11 inbox -> fixed-verified codescout:2e44c4f3-0c75-4406-8595-2edd5c9accba'
session: e15cfd75-25a3-45d1-a567-17b50775b833
severity: med
status_since: 2026-12-11
tool: doc
---

**Which rule holds:** the agent needs three or more calls to recover (rule: three or more calls), and the error text gives no corrective hint.

**What happened (2026-11-22, one session, filing the entry for a gate flake):**

1. `codescout call doc '{"action":"create","collection":"bugs","kind":"bug","title":"...","extra":{...}}'` created the entry. The file body holds the skeleton as bold labels (`**Summary:** what is broken, and who is affected.`), not as headings.
2. `doc update` with `body_edits` on `## Summary` and the other sections failed: `body_edits[0]: no headings found in file — hint: The file contains no Markdown headings to navigate`. The bugs readme says "Then fill the sections in the entry file", so it points a session at sections that a heading edit cannot reach.
3. `doc update` with `--text body -` failed: `doc(action="update") was given nothing to change`. The field must be the JSON Pointer `/patch/body`. The call-doc help text and the box readme do not show this form for an entry body.
4. `doc update` with `--text /patch/body -` worked.

Three calls after the create, and one more to confirm the file. Earlier in the same session closing an entry hit a fourth, separate refusal: `patch.frontmatter` is not a field (`unknown field frontmatter, expected one of status, title, owners, ...`), the status goes directly in `patch`. That one is also in the closing-script friction, and is not repeated here.

**The operator's wish, 2026-11-22:** no two-step flow anywhere, if it can be avoided. Read as: filing an entry should be one call that takes the body, or one verb that does both.

**Measured later the same day:** a `create` that carries the body (`--text body -`) keeps the body and drops the skeleton, in one call. So the two-step flow is not forced; the readme only tells a session to leave the body out. That is its own entry: `2026-11-22-the-bugs-readme-says-to-leave-the-body-out-of-a-create-which`.

**Related, not the same:** `filing-a-bug-in-the-bugs-box-needs-hand-written-json`, `closing-a-bugs-box-entry-takes-a-hand-made-script`.

## Evidence (auto)

- row 407058 · call:doc · missing_required_param · 2026-11-22 12:01:13.311 · doc(action="update") was given nothing to change — hint: Pass patch={...} naming at least one of status, title, owners, tags, topic, time_scope, extra, body, body_edits, params — e.g. patch={"status":
- row 407052 · call:doc · - · 2026-11-22 12:00:59.552 · body_edits[0]: no headings found in file — hint: The file contains no Markdown headings to navigate — hint: Check heading name and action.
- row 406487 · call:doc · unknown_enum_value · 2026-11-22 11:26:14.972 · doc(action="update"): unknown field `frontmatter`, expected one of `status`, `title`, `owners`, `tags`, `topic`, `time_scope`, `extra`, `body`, `body_edits`, `params` — hint: this object declares addi
- row 406322 · read_file · il1_read_overlaps_symbol · 2026-11-22 11:18:26.973 · source range overlaps named symbol(s): 'Builder<'a, 'b>/permissions' — hint: Use symbols(name='Builder<'a, 'b>/permissions', include_body=true) to read the body directly. Pass force=true to read the r

## Now

The bugs collection readme and the built-in `issues` template now show how to file the report in one call. Give `--text body -` for standard input or `--text body bug-report.md` for the file form. Both forms take the title, severity, and report in the same add.

In temporary Git checkouts, the exact file example from the collection readme stored the body, severity, and anchor in one commit. The stdin example displayed by a collection made with `box new issues` stored the supplied report in one commit as well. The built-in template passed its 2,000-byte body limit, and `scripts/gate.sh --check` passed.

Guidance update `ee99eed7d` (patch-id `8452aad0c8bdc0f3d1278aeb4c3baa5309dd5f88`). The friction status awaits a re-measurement under the box rules.

## Closed

Re-measured 2026-12-11 in a scratch repo with the installed binary: `box quality/bugs add --kind bug --title T --severity med --text body -` (stdin) and `--anchor src/parser.rs --text body bug-report.md` (file) each filed the bug with severity and body in one call and one commit. The guidance of ee99eed7d is in the repo readme (docs/boxes/quality/bugs/readme.md:73) and in the issues template (src/cli/boxes/templates/issues/readme.md:38). The installed binary is older than that commit: `box new issues` from it did not copy the `--text body` example, so run ./scripts/rb.sh to see it in a fresh collection.
