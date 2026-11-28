---
kind: entry
status: wontfix
title: The bugs readme says to leave the body out of a create, which sends a session into a three-call fill, although a create that carries the body keeps it in one call
closed: 2026-11-28
created: 2026-11-22
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-22 inbox created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-11-28 inbox -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: e15cfd75-25a3-45d1-a567-17b50775b833
severity: med
status_since: 2026-11-28
tool: doc
---

**Which rule holds:** the error text or guidance is wrong or misleading (the readme), and it led to three or more calls to recover (see the related entry).

**What the readme says** (`codescout box bugs`, section "How to add"): "Run this from the repository root, and leave the body out: the entry takes the skeleton below. Then fill the sections in the entry file."

**What was measured (2026-11-22, tree `220fe113a`):**

- A create without a body left a file whose body was the skeleton as bold labels (`**Summary:** what is broken, and who is affected.` and so on). Filling it took three more calls, listed in `2026-11-22-filing-a-bugs-box-entry-takes-two-steps-create-then-fill-and`.
- A create that carried the body in the same call, `codescout call doc '{"action":"create","collection":"bugs","kind":"bug","title":"...","extra":{"severity":"low"}}' --text body - <<'EOF' ... EOF`, wrote the file with the given body. The skeleton text was not in the file (`grep -c "what is broken, and who is affected"` gave 0, the first lines of the given body gave 1), and `codescout box bugs check` reported no findings. One call, no fill step.

So the one-call path works, and the readme tells a session not to use it. The "leave the body out" advice has no stated reason. It may have been written for the `add` verb that box core part 2 has not merged (see `filing-a-bug-in-the-bugs-box-needs-hand-written-json`), but that is not measured here.

**The operator's wish, 2026-11-22:** no two-step flow anywhere, if it can be avoided. This friction is the cheapest way to meet it for bugs: the readme names the one-call form.

**Not measured:** whether a body that lacks the skeleton's labels is accepted by every check of the box (only `codescout box bugs check` ran), and whether `fields` such as `unverified` need the `extra` map in the same call (here `severity` did, and worked).

**Related:** `2026-11-22-filing-a-bugs-box-entry-takes-two-steps-create-then-fill-and` (its "Not measured" line is answered by this entry).

## Evidence (auto)

- row 407111 · call:doc · - · 2026-11-22 12:03:00.257 · `id`: no catalogued document of this repository has the key `conventions`; if the file exists, run librarian(action="reindex") and retry, or pass its 16-hex id
- row 407110 · call:doc · - · 2026-11-22 12:03:00.200 · artifact not found: conventions
- row 407109 · call:doc · - · 2026-11-22 12:03:00.159 · `id`: no catalogued document of this repository has the key `conventions`; if the file exists, run librarian(action="reindex") and retry, or pass its 16-hex id
- row 407106 · run_command · - · 2026-11-22 12:02:56.006 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"action\":\"$a\",\"artifact_id\":\"con — hint: Put the body after the command with
- row 407058 · call:doc · missing_required_param · 2026-11-22 12:01:13.311 · doc(action="update") was given nothing to change — hint: Pass patch={...} naming at least one of status, title, owners, tags, topic, time_scope, extra, body, body_edits, params — e.g. patch={"status":

## Closed

Commit 0183b6177 rewrote the bugs readme. 'How to add' now says `codescout box bugs add --title ... --anchor <path>` and fill the template. The 'leave the body out' advice and the two-step create-then-fill flow are gone.
