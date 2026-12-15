---
kind: entry
status: open
title: 'A box cannot hold a folder of collections: an address has one ''/'', so harness/evals/<topic> is refused and topics become flat sibling collections'
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
severity: low
status_since: 2026-12-15
anchors:
- src/librarian/lifecycle/address.rs#parse_target sha256:aaa8a107af4ac754d6ab2b999e5d5a12166131e9f1f684a8e6be3122091940cc
- src/librarian/lifecycle/address.rs#Address sha256:9097b9dfe78687d75d675bb75aab32bc8e950f45fc508f5eb118073b0cfddeca
---

**Symptom (2026-12-15):** In overseer I made a box `harness` whose evals are split by topic. The operator asked for one folder `evals` holding a collection per topic. `codescout box new harness-evals harness/evals/context-miner --title "..."` refused (run in a throwaway repo, codescout of 2026-12-15):

```
NOT DONE — "harness/evals/context-miner" is not a key or an address <box>/<collection>; give lowercase letters, digits and single hyphens, as in notes or work/notes
```

So the topics became flat sibling collections `harness/evals-context-miner` and `harness/evals-classifier` (overseer commit 63a931dd), each with its own readme; the group "evals" exists only as a name prefix.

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

**Workaround:** sibling collections with a shared prefix (`evals-<topic>`) and one template (`harness-evals` in overseer `.codescout/box/templates/`).

**Related:** knowledge/horizon `2026-11-24-one-box-holds-several-ledgers-and-streams-runtime-takes` (adopted: one box holds several collections); `docs/superpowers/specs/2026-11-24-box-collections-design.md`.
