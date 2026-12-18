---
kind: entry
status: fixed-verified
title: rustfmt on src/main.rs can reformat peers' module files; no per-file formatter was at hand, so a git status check followed
closed: 2026-12-18
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:d3ccfbaf-052e-486b-b7ba-85efdd13a9ab'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: d3ccfbaf-052e-486b-b7ba-85efdd13a9ab
severity: low
status_since: 2026-12-18
tool: run_command
---

## Evidence (auto)

- row 425221 · edit_code · write_blocked_read_only · 2026-11-23 09:43:54.355 · File writes are disabled: the active project is <project> and it was activated read-only. To write somewhere else without disturbing it, pass workspace='<absolute path of the 
- row 425216 · edit_code · write_blocked_read_only · 2026-11-23 09:43:40.996 · File writes are disabled: the active project is <project> and it was activated read-only. To write somewhere else without disturbing it, pass workspace='<absolute path of the 
- row 425210 · read_file · il1_read_overlaps_symbol · 2026-11-23 09:43:20.404 · source range overlaps named symbol(s): 'rewrite_trailing_help', 'takes_a_value_next', 'tests/cmd' — hint: Use symbols(name='rewrite_trailing_help', include_body=true) to read the body directly. Pass f
- row 425099 · call:doc · unknown_enum_value · 2026-11-23 09:38:14.893 · unknown action 'help' — expected one of: find, get, create, update, move, delete, graft, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment, gather, lis

## Now

Verified on 2026-12-10 in a temporary Cargo project. The manual command printed by `fmt-mine.sh` after an ownership refusal used bare `rustfmt` on the listed paths. Following it for a module root also rewrote a sibling source file that was absent from the message. See [[2026-12-10-fmt-mine-suggests-recursive-rustfmt-after-an-ownership]].

The refusal now prints `rustfmt --edition 2021 --config skip_children=true -- <paths>` once ownership is settled. The regression executes the emitted command and checks the named file was formatted and that the unlisted module retained its exact bytes. This was verified on rustfmt 1.10.0-stable.

Commit `6de42b69fdb0166ebb64ec8510cdf9870753d9fb`, stable patch-id `f72fc194d42761be266f57d9000bea82fbbb4bc0`. `bash tests/fmt-mine.sh` and `./scripts/gate.sh --check` passed. This is a local verification.

## Closed

Re-measured 2026-12-18: fix 6de42b69f is an ancestor of experiments and of installed bb40a5ffc. Replay: tests/fmt-mine.sh (throwaway cargo projects) runs the printed rustfmt command against a peer module and passes.
