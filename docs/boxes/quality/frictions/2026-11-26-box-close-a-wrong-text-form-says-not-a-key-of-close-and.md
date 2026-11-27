---
kind: entry
status: fixed-verified
title: 'box close: a wrong --text form says ''not a key of close'' and never shows the FIELD SOURCE form'
closed: 2026-11-27
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e3d5a776-3201-4d4e-b1bf-38c3a6e15aea
severity: low
status_since: 2026-11-27
tool: box
---

Called: box laws close <key> dropped --text "probe finished" -. Answer: "probe finished is not a key of close; the keys are: status, text (or reason)". Next try with --text "probe finished" answered "--text needs a field and a source: --text FIELD SOURCE". The working form was --text reason - with the text on stdin. Cost: two failed calls. The first message names the keys but not the form. Suggested fix: when the token after --text is not a key, say 'use --text reason - and put the text on stdin' in that same message.

## Evidence (auto)

- row 473499 · call:box laws/close · - · 2026-11-26 21:41:57.644 · exit code 2: `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)
- row 473497 · call:box laws/close · - · 2026-11-26 21:41:54.943 · exit code 2: `probe finished` is not a key of `close`; the keys are: status, text (or reason)
- row 473490 · call:box laws/add · - · 2026-11-26 21:41:38.493 · exit code 2: anchor `docs/does-not-exist-zz.md`: the file does not exist
- row 473485 · run_command · buffer_ref_expired · 2026-11-26 21:40:52.618 · background job ref not found: @bg_00000001 — hint: Buffer refs expire when the session resets, but a background job does not stop with it. A job under this handle may still run: - pid 1428072 · starte

## Closed

Fixed before this triage, by 83de0ec42 (2026-11-27 03:42, fix(box): show how to pass a close reason on stdin). The answer to --text "probe finished" - now ends with ". To supply a reason, use `--text reason -` and put the reason on stdin" (src/cli/boxes/write/rewrite.rs:257), and the test table of close pins it (the case ["cache","done","--text","probe finished","-"]). I read the code and the test; I did not run the binary. The fix is a better message, not a lenient reading of the inline text: an agent that writes the text inline still pays the second call.
