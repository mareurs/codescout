---
kind: entry
status: fixed-verified
title: box add refuses a second law at an anchored file unless distinct_from names the first, though several laws about one file is the normal case
closed: 2026-11-27
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 7709ca50-4bd6-4cbc-8e55-c873bf6b95ba
severity: low
status_since: 2026-11-27
tool: box add
---

What happened: I filed seven laws anchored at the same file (`docs/boxes/runtime/probes/readme.md`). The first was filed. The other six `codescout box knowledge/laws add` calls failed with "an overlapping anchor ... unless the readme lists the kind in shared_anchor_kinds or the JSON names that entry in distinct_from". I had sent the six in a loop without `distinct_from`, so all six failed alike; the retry with `"distinct_from": [<keys filed so far>]` worked.

Why it is a friction and not only my loop: the readme of `knowledge/laws` says "Anchor each entry at the files it is about", so several laws on one file is the expected case. The collection declares `anchored_kinds` and `judged_kinds` and no `shared_anchor_kinds`, which is the declared escape. The hint to use `distinct_from` appears only in the refusal.

Cost: 6 failed `call:box knowledge/laws/add` rows.

Idea: declare `shared_anchor_kinds: [law, gotcha]` in the laws readme, or say in the `add` help that a second entry at an anchored file needs `distinct_from`.

## Evidence (auto)

- row 475873 · read_file · json_path_unsupported · 2026-11-26 23:54:53.951 · unsupported json_path segment '[?(@.severity=='high')]' — hint: Supported forms: '.key', '["key"]' / '['key']' (quoted key — use for keys containing '.'), '[N]' (non-negative integer), '[-N]' (negativ
- row 475668 · call:box knowledge/laws/reaffirm · - · 2026-11-26 23:41:40.418 · exit code 2: anchor `docs/boxes/runtime/probes/readme.md`: the file differs from HEAD (staged or unstaged changes); commit it first, so that the hash matches committed code
- row 475666 · call:box knowledge/laws/reaffirm · - · 2026-11-26 23:41:34.987 · exit code 2: anchor `docs/PROBES.md`: the file differs from HEAD (staged or unstaged changes); commit it first, so that the hash matches committed code
- row 475665 · call:box knowledge/laws/reaffirm · - · 2026-11-26 23:41:34.801 · exit code 2: anchor `docs/boxes/runtime/probes/readme.md`: the file differs from HEAD (staged or unstaged changes); commit it first, so that the hash matches committed code
- row 475664 · call:box knowledge/laws/reaffirm · - · 2026-11-26 23:41:34.641 · exit code 2: anchor `docs/boxes/runtime/probes/readme.md`: the file differs from HEAD (staged or unstaged changes); commit it first, so that the hash matches committed code

## Closed

Half done before, half now. Fix: dc90ef6f3 (readme of `knowledge/laws`).

Already true at HEAD: the `add` help (`codescout box help add`, source `src/cli/boxes/core.rs`) says that a live entry holding an overlapping anchor refuses the add, unless the readme lists the kind in `shared_anchor_kinds` or the JSON names that entry in `{"distinct_from": ["<key>"]}`. That is the entry's second idea. The refusal carries the same remedy.

Not done, on purpose: the first idea, `shared_anchor_kinds: [law, gotcha]` in the laws readme. The spec `docs/superpowers/specs/2026-11-26-judge-anchored-kinds-design.md` (line 50) says a box that lets two laws share an anchor would silently stop judging laws, so a second law at a held anchor must stay a deliberate act (`distinct_from`).

Changed now: the anchor rule of the laws readme says that a held file refuses a second entry unless the JSON names the holder in `distinct_from`, and that several laws on one file are filed one after the other with the keys filed so far. `codescout box knowledge/laws check` reports nothing about the readme; its one finding is a suspect anchor of another law.

Limits: this is a text change, not code, so no test covers it. I did not re-run the loop of seven laws. The refusal still happens on the first call of a batch; only the text an agent reads before the call changed.
