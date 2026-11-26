---
kind: entry
status: inbox
title: 'box close: a wrong --text form says ''not a key of close'' and never shows the FIELD SOURCE form'
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
session: e3d5a776-3201-4d4e-b1bf-38c3a6e15aea
severity: low
status_since: 2026-11-26
tool: box
---

Called: box laws close <key> dropped --text "probe finished" -. Answer: "probe finished is not a key of close; the keys are: status, text (or reason)". Next try with --text "probe finished" answered "--text needs a field and a source: --text FIELD SOURCE". The working form was --text reason - with the text on stdin. Cost: two failed calls. The first message names the keys but not the form. Suggested fix: when the token after --text is not a key, say 'use --text reason - and put the text on stdin' in that same message.

## Evidence (auto)

- row 473499 · call:box laws/close · - · 2026-11-26 21:41:57.644 · exit code 2: `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)
- row 473497 · call:box laws/close · - · 2026-11-26 21:41:54.943 · exit code 2: `probe finished` is not a key of `close`; the keys are: status, text (or reason)
- row 473490 · call:box laws/add · - · 2026-11-26 21:41:38.493 · exit code 2: anchor `docs/does-not-exist-zz.md`: the file does not exist
- row 473485 · run_command · buffer_ref_expired · 2026-11-26 21:40:52.618 · background job ref not found: @bg_00000001 — hint: Buffer refs expire when the session resets, but a background job does not stop with it. A job under this handle may still run: - pid 1428072 · starte
