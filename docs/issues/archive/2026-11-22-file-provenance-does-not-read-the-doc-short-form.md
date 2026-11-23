---
id: df1e243c099a015e
kind: bug
status: fixed
title: 'file-provenance does not read the doc short form: a codescout doc create or update leaves no write target'
tags:
- cluster/selector-narrower-than-its-population
closed: 2026-11-22
opened: 2026-11-22
owner: marius
severity: low
unverified: 'fmt-mine.sh was not run on a file written only through the short form, before or after the fix, so the claim in Evidence that it refuses such a file rests on reading lines 89-91 of it. No end-to-end scan isolated the short form: the file tested also had a JSON-form write.'
---

# BUG: file-provenance does not read the doc short form: a codescout doc create or update leaves no write target

## Summary

`bundled/write_targets.py` reads a `doc` write issued through the shell only when the command is `codescout call doc …` (`_DOOR`, line 235). The short form `codescout doc create|update|move|link …` (landed on `experiments` in `2c8d9675a`) names the same write, and the scan reads it as no write at all: `door_calls` returns `[]` and `static_targets` yields nothing.

## Class fit

The class is a selector narrower than the population it names. `_DOOR` selects the door's shell commands, and the door now has two spellings (`codescout call doc <json>` and the four short verbs), so the selector sees one of the two forms and the writes of the other are never counted.

## Symptom (Effect)

A file written by `codescout doc create --rel-path docs/x.md …` or changed by `codescout doc update <id> …` has no owner in `file-provenance.py`. The file reads `UNKNOWN`, never `MINE`. `bundled/fmt-mine.sh` puts `UNKNOWN` with `SHARED` and `PEER` in the list it refuses (lines 89-91), so it refuses to format such a file even when the session wrote it.

## Reproduction

```
python3 -I -c "
import sys; sys.path.insert(0, 'scripts')
import write_targets as w
for c in ['codescout call doc \'{\"action\":\"create\",\"rel_path\":\"docs/x.md\",\"title\":\"t\"}\' --text body -',
          'codescout doc create --kind spec --title t --rel-path docs/x.md --body -',
          'codescout doc update 0123456789abcdef --body -']:
    print(w.door_calls('Bash', {'command': c}), list(w.static_targets('Bash', {'command': c})))
"
```

Output, 2026-11-22: the JSON form gives `docs/x.md`; both short-form commands give `[]` and `[]`.

## Environment

`experiments` at `73fe60306`. No existing test covers the short form: `tests/test_door_write_targets.py` has only `codescout call doc` commands.

## Root cause

`_DOOR = re.compile(r"(?:^|[;&|(\n])\s*codescout\s+call\s+doc(?=\s)")` names one spelling. The short verbs take flags (`--rel-path`, `--new-rel-path`, `--src`, `--dst`) and a positional id, not a JSON object, so `_door_object` cannot parse them either.

## Evidence

Measured 2026-11-22 over the 819 Claude history files modified since 2026-11-18 (read-only script, scratchpad, not filed): 5 short-form write commands (3 `create`, 2 `update`) from 2 sessions, against 48 JSON-form door writes. The short form is 5 of 53, 9 percent. The count is small because the binary and the prompt that teach the short form reached sessions only on 2026-11-21, and most sessions still run the old ones; it grows with adoption. The scan reads the command text of `Bash` and `run_command` only, so a call made inside a `codescout py` script is in neither count.

The direction of the error is the safe one: the file reads `UNKNOWN`, which the tool never renders as "not mine" (`bundled/file-provenance.py` docstring, line 37). The cost is a false refusal, not a false attribution. This record has not exercised `fmt-mine.sh` on such a file; it read lines 89-91 only.

## Hypotheses tried

N/A

## Fix

Done in 9cb404de6: `write_targets.door_calls` also returns one door-shaped object for each `codescout doc create|update|move|link` in the shell syntax of a command, so `static_targets` and `catalog_targets` need no change. Create gives `{"action":"create","rel_path":…}`, update gives `{"action":"update","id":…}`, move gives `{"action":"move","id":…,"new_rel_path":…}`, link gives `{"action":"link","src_id":…,"dst_id":…}`. Every shape that is not certain stays UNKNOWN, as for the JSON form: `--project`, `--repo` on create, `$` or a backtick in a field that names a target, an unknown flag, a missing id or path.

## Tests added

`tests/test_door_write_targets.py`: 12 short commands, each with the targets of its JSON form (25 cases red first, 155 green); 17 shapes that attribute nothing; the write/read split; shell tools only. Mutation: with the literal-target check removed, 2 tests failed. A mutation of the `--project` refusal survives, and it is an equivalent one: the value of the flag becomes an extra positional argument, which the rule against extra positionals refuses.

## Workarounds

Use `codescout call doc '<json>'` for a write whose file a session must format with `fmt-mine.sh`.

## Resume

None. Gate on experiments, 2026-11-22: FMT, CLIPPY, LEAN and DEFAULT exit 0, Python light lane 2342 passed.

## Fix provenance

- **SHA:** `9cb404de6` (`experiments`)
- **patch-id:** `92d8b432b897`

## References

- `bundled/write_targets.py:235` (`_DOOR`), `bundled/write_targets.py:358` (`door_calls`)
- `src/cli/doc.rs` (`CreateArgs`, `UpdateArgs`, `MoveArgs`, `LinkArgs`)
- `2c8d9675a`: the short form routed through the door
- Residual `2026-11-20-door-writes-in-the-real-transcripts-60-days-3-sessions-ran`: a rerun of it needs this fix first
