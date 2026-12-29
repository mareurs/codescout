---
kind: entry
status: fixed-verified
title: 'box reaffirm --anchor: a function inside a file-level IIFE is ''not found'', and the hint says to commit a file that is already committed'
closed: 2026-12-29
created: 2026-12-26
entry_kind: friction
friction_kind: other
log:
- '2026-12-26 inbox created codescout:2e933b1a-0cc4-4d3c-ba14-82e045d4d6bf'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 2e933b1a-0cc4-4d3c-ba14-82e045d4d6bf
severity: low
status_since: 2026-12-29
tool: box
---

Reproduction: a JavaScript file whose whole body is one IIFE `(() => { function helper() {} })();`, committed. `codescout box <box> reaffirm <entry> --anchor path/file.js#helper` answers "NOT DONE — anchor: symbol `helper` not found in the file" and then "an anchor names a file that is committed as it is: commit the file first, then repeat the call". The file is committed and clean, so the hint sends the agent to a commit that changes nothing. `symbols(path, name="helper")` finds the function under the name path `<function>/helper`. Expected: the refusal names the name path that would match (or the anchor resolves a bare name that is unique in the file), and it leaves out the commit hint when the file equals HEAD. Workaround used: anchor another symbol.

## Now

Fixed on `experiments` in merge `68f608928` (commits `e4b6f5598`, `fefb94678`, `dd76d22fd`, `d0eb506a9`, `78837fba2`; Opus High r5 `APPROVE`; post-merge `196/196` lib tests + `clippy --lib -- -D warnings` green):

1. `src/ast/parser.rs`: file-level JS/TS IIFEs (arrow, anonymous, named, parenthesized, unary, await, `.call`/`.apply`, comment-led) now extract their inner declarations under `<function>` / `<name>` strictly in anchorable mode (`data_consts == true`), preserving `extract_symbols_from_source` LSP fallback for library files and leaving `edit_code` untouched.
2. `src/librarian/lifecycle/anchor/{mod.rs,prepare.rs}` + `src/cli/anchors.rs` + `src/memory/intent/decisions.rs` + `src/cli/boxes/write.rs`: explicit `--anchor` targets resolve unique segment-boundary suffixes (`path/file.js#helper` -> `path/file.js#<function>/helper`), deduplicate and clash-check on canonical targets, and emit `understood` notes in text & JSON across `add`, `reaffirm`, `supersede`, and `codescout anchors --anchor`. Stored-anchor re-hashing (`reaffirm` without `--anchor`, `anchors --reaffirm`, `WorktreeHasher`, `anchor_gate`) remains exact-only so deleted top-level symbols never rebind silently. Ambiguous bare/IIFE matches list candidates (and suggest whole-file anchoring when sharing `<function>`).
3. `PrepareError::needs_commit()` restricts the "commit the file first" hint strictly to `Untracked | Differs` (and restricts stored-anchor replace advice to `Anchor | Missing | Outside | Ignored`), omitting it on clean committed files (`== HEAD`).

Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed release binary `a8b7bc07b` (merged `68f608928`) in a scratch git repo with committed `(() => { function helper() { return 42; } })();`:
- `add --anchor file.js#helper` resolved and printed `understood: anchor: file.js#helper read as file.js#<function>/helper`.
- `reaffirm <key> --anchor file.js#missing` exited 2 with `NOT DONE — anchor \`file.js#missing\`: symbol \`missing\` not found in the file` and omitted `"commit the file first"`.
