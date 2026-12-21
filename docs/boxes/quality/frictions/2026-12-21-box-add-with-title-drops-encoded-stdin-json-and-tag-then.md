---
kind: entry
status: fixed-verified
title: box add with --title drops --encoded - stdin JSON and --tag, then files and commits the entry with exit 0 and only a note
tags:
- box
closed: 2026-12-21
created: 2026-12-21
entry_kind: friction
friction_kind: silent-failure
log:
- '2026-12-21 inbox created codescout:e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4'
- '2026-12-21 inbox -> fixing codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 fixing -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4
severity: med
status_since: 2026-12-21
tool: box
---

**Observed (two cases, one cause):** `box add` with `--title` given files and commits an entry with exit 0, while two inputs the agent meant are dropped with only a `note:` line.

1. `codescout box <collection> add --kind bug --title T --encoded - <<'EOF' {"tags":["<area>"],"text":{"body":"..."}} EOF` exited 0 and committed, printing `note: ignored -: the title, kind and status are flags, ... and the body goes in the JSON or in --text body -`. The entry held the template body and no tag. Recovery cost three calls (`box help edit`, an `edit` with 8 `--old/--new` pairs to replace the template, `edit --tag <area>`) plus a manual commit.
2. `codescout box <collection> add ... --tag eval` filed the entry with no tag; edits through `fields` (reserved) and a patch key failed and cost turns. What works: the add JSON `{"tags": ["eval"]}`, or afterwards `codescout box <key> edit <entry> --tag eval`.

Both seen 2026-12-18 in a consumer repository.

**Cause (read, 2026-12-21):** `add_args` in `src/cli/boxes/write.rs` (~L600-700): `--encoded` takes no value, so `-` falls into `rest` and is ignored; JSON is read from stdin only when no JSON argument and no `--title` are given (`json_on_stdin: self.json.is_none() && self.title.is_none()`, ~L218). `--tag` is not a declared field, so `--tag eval` also lands in `rest`; the ignored-note names the flags and the body but not where tags go. `edit` and `find` take `--tag`; `add` does not.

**Status at 0.15.0:** still shows (source read; the note exists, so "without a warning" no longer holds, but the entry is still filed and committed without the tag or body).

**Fix wanted (per ADR 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it):** `add --tag T` sets the tag as `edit --tag` does, and `--encoded -` (or a `-` with stdin piped) reads the JSON from stdin even with `--title`; failing that, refuse with exit 2 and write nothing. A note after an exit-0 commit is easy to miss. Related family: [[2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals]].

Promoted from a consumer repository's frictions box (two entries of 2026-12-18).

## Now

Fix landed in 0549be1e6 on experiments (not pushed, binary not yet rebuilt). Re-verify live after ./scripts/rb.sh and /mcp before closing fixed-verified.

## Closed

Live-verified on rebuilt target/release/codescout (2026-12-21 14:04:57, includes 0549be1e6) in a scratch repo: (1) `box memories/notes add --title T1 --tag eval --tag cli --text body -` exited 0 with tags [eval, cli] and body "hello"; (2) `add --title T2 --encoded -` with `{"tags":["area"],"body":"hello"}` exited 0 with tag [area] and body "hello"; (3) `add --title T3 --encoded -` with invalid key `text` exited 2 (`NOT DONE`) and created no file. CLI behavioral friction; verified by live replay rather than a usage.db error-rate probe.
