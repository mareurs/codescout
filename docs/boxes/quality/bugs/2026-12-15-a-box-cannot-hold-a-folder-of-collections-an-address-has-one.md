---
kind: entry
status: fixed
title: 'A box cannot hold a folder of collections: an address has one ''/'', so harness/evals/<topic> is refused and topics become flat sibling collections'
anchors:
- src/librarian/lifecycle/address.rs#parse_target sha256:aaa8a107af4ac754d6ab2b999e5d5a12166131e9f1f684a8e6be3122091940cc
- src/librarian/lifecycle/address.rs#Address sha256:9097b9dfe78687d75d675bb75aab32bc8e950f45fc508f5eb118073b0cfddeca
closed: 2026-12-15
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-15 open -> landed codescout:d1d6f030-29df-4658-823a-f71cf4cd57ee'
- '2026-12-15 landed -> fixed codescout:d1d6f030-29df-4658-823a-f71cf4cd57ee'
severity: low
status_since: 2026-12-15
---

**Symptom (2026-12-15):** In external consumer I made a box `harness` whose evals are split by topic. The operator asked for one folder `evals` holding a collection per topic. `codescout box new harness-evals harness/evals/context-miner --title "..."` refused (run in a throwaway repo, codescout of 2026-12-15):

```
NOT DONE — "harness/evals/context-miner" is not a key or an address <box>/<collection>; give lowercase letters, digits and single hyphens, as in notes or work/notes
```

So the topics became flat sibling collections `harness/evals-context-miner` and `harness/evals-classifier` (external consumer commit 63a931dd), each with its own readme; the group "evals" exists only as a name prefix.

**Cause:** `parse_target` in `src/librarian/lifecycle/address.rs` reads one `/` as `<box>/<collection>` and refuses a second: `"has more than one '/'"`. `Address` holds exactly `box_key` and `collection`; `Address::dir` is `docs/boxes/<box>/<collection>` and `Address::readme_key` is `<box>-<collection>`. `address_of` in `src/cli/boxes/new.rs` turns that refusal into the message above. There is no level between a box and a collection.

**Wanted:** a box may hold a folder of collections, at any depth: `harness/evals/context-miner`, `harness/evals/classifier`, folder `docs/boxes/harness/evals/<topic>/`. The keys are derived, as today:
- the readme key of a collection joins the path with `-` (`harness-evals-context-miner`), the rule `readme_key` already uses for two parts;
- a group folder (`evals`) has a readme of kind `group` (or no readme), and `codescout box harness/evals` lists its collections, as `codescout box harness` lists the collections of a box;
- a bare name or a shorter address still resolves when one collection holds it (`evals/context-miner`), and an ambiguous one names the candidates, as a bare collection name does today;
- a core verb on a group runs over its collections (`codescout box harness/evals find ...`), as it does on a box.

**Must hold:**
- A derived key that a flat collection already holds is refused at `box new`, naming the holder: `harness/evals-context-miner` and `harness/evals/context-miner` derive the same key.
- `box mv harness/evals-context-miner harness/evals/context-miner --apply` moves an existing flat collection into the group, with its entries and `files/`, and rewrites the citations.
- The key space (`.codescout/key-space.toml`), `box check`, the layout scripts of the box-layout skill and the derived index read the deeper folders.

**Decisions (2026-12-15, operator):** variant A, nested folders, over a separate box `harness-evals` and over a `group:` readme field.
- A group folder holds no readme. A folder is a collection or a group, never both; `box check` refuses a collection inside a collection. `place` stays a function of the path alone (the reason the box-collections spec chose a fixed depth).
- A bare name matches the last segment of a collection path. `x/y` reads as `<box>/<collection>` first, then as a suffix of a collection path. Several matches name every candidate.
- Any depth, no fixed limit.
- `scripts` and `files` are refused as a group or collection segment. A group has no `scripts/` of its own in the first version; a core verb on a group runs over its collections.
- The `/`-address is a CLI form only. Citations stay on keys: the readme key joins the box and the path with `-`, so `[[repo/key]]` reaches a nested collection with one `/`.
- Order: this first, then cross-repo citations (`2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another`).

**Impact (measured 2026-12-15):** a newtype for `Address::collection` gave 59 compile errors in 27 files (`cargo check --workspace --all-targets`). The compiler does not see the string layer: `place` (`below.len() != 3`), `key_of` / `collection_readme_parts` (a nested readme would get its folder name as key), `collection_addresses`, `entry_files_of`, `in_scripts_folder`, `names::target_name`. Outside Rust: `COLLECTION_README` in claude-plugins `box-layout/layout_changes.py`, `grown_boxes` in `docs/boxes/scripts/measure.py`, `<box>/<collection>` in `src/prompts/mod.rs` and `src/prompts/guides/context-miner.md`, and decision i of `docs/superpowers/specs/2026-11-24-box-collections-design.md`. Depth-agnostic already: `derived/scan.rs`, `commit.rs`, the `files/` moves of `promote.rs`, the verb tests' `parent.parent`.

**Workaround:** sibling collections with a shared prefix (`evals-<topic>`) and one template (`harness-evals` in external consumer `.codescout/box/templates/`).

**Related:** knowledge/horizon `2026-11-24-one-box-holds-several-ledgers-and-streams-runtime-takes` (adopted: one box holds several collections); `docs/superpowers/specs/2026-11-24-box-collections-design.md`.

## Fix provenance

- **SHA:** `0b428648b601fc67beb2aff4a79dd474b662c111` (`experiments`)
- **patch-id:** `9be640c3d69b9e077c77ffcd42cd0e2e385c870d`
- **SHA:** `55bafe0809b3b2ce900eeb347628d6f99681f970` (`experiments`)
- **patch-id:** `4074d16176fb638a8923eb8a9333d610d96c4371`
- **SHA:** `3e53a0e4a1967076604e4aaabb4fc93415a06d23` (`experiments`)
- **patch-id:** `546cca4d32134d6d437e4c18b882b7f329982831`
- **SHA:** `c1b2448cc409180851e96f569e7e887172d7161b` (`experiments`)
- **patch-id:** `46b27a108b73736058beeed200f7f4580d2707da`
- **SHA:** `8b919fd2bc544e4220896f43b0dc440df4b8e32b` (`experiments`)
- **patch-id:** `54bcc12c5bbcfb482ee994f9552728b66a84c2c0`
- **SHA:** `4aa2ca725a634596d36e27465e1f7a64e42baaf0` (`experiments`)
- **patch-id:** `9a0cd27ab890e46bc4b921391bb2ec4036895266`
- **SHA:** `4978299020c2580aedca1b222a7850f2db50adb6` (`experiments`)
- **patch-id:** `8a6b75def89d4a1f79bcc2e8c79f3232af07b9f7`

## Closed

Fixed on experiments (commits in § Fix provenance). Verified: the gate passed on the rebased branch (fmt, clippy, lean and default nextest, Python light), and the end-to-end test a_nested_collection_works_end_to_end drives new, add, list, show, find and a flat-to-nested mv on a group. The claude-plugins reader layout_changes.py takes the nested form (claude-plugins 2d67c231). Open items live in the scratch residual 2026-12-15-nested-collections-plugin-change-and-deferred-minors-after and in docs/sdd/2026-12-15-nested-collections/.
