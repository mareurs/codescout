---
kind: entry
status: fixed
title: Box JSON answers leave out unparsed or unreadable entries and collections without saying so
anchors:
- src/cli/boxes/timeline.rs#decisions_json sha256:febe3bba6f08f62bf85b25ed8f7bd247c4c3ba575ae700fb444017d12fbf81a6
- src/cli/boxes/timeline.rs#timeline_json sha256:d8fdd0cc2fdecd5675cea5c4953076a56b54a34d385daeb605d729b2844ac64f
closed: 2026-12-26
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:7c91c80f-2c6d-4ad2-9539-6483942a3c02'
- '2026-12-26 open -> taken codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
- '2026-12-26 taken -> landed codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
- '2026-12-26 landed -> fixed codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
severity: med
status_since: 2026-12-26
---

**Summary:** Three JSON read answers leave out what codescout could not load, and nothing in the answer says so. A consumer cannot tell "nothing is there" from "something was not read". `box <address> list --json` does say it, in `unparsed` and `unread`.

**Reproduction** (0.15.0, 2026-12-26, a throwaway repository with `k/adr` and `k/residuals`, each with one good entry and one whose front matter is not valid YAML). Every call exits 0.

| State | `box k/residuals list --json` | The answer that is silent |
| --- | --- | --- |
| Malformed entry in `k/residuals` | `unparsed` names it | `box --json`: `hot: 1, unread: 0, problem: null` |
| Malformed decision in `k/adr` | names it | `box decisions --json`: one decision. `box timeline --json`: no item of it. Neither has a field for it. |
| Folder of the collection cannot be read (mode 000) | - | `box --json`: the collection is absent |
| Readme of the collection is gone, entries still there | refuses, names the reason | `box --json`: the collection is absent |
| `docs/boxes/k/issues` is a symlink to nothing | - | `box --json`: absent |
| An entry file is a symlink to nothing | not named: `unparsed` holds only the malformed file, `unread: []` | `box --json`: absent |

**Second gap, same answers:** an item of `box timeline --json` gives `box` as the bare collection name (`Row::collection`), with no address. When two boxes both hold a collection `adr`, a consumer cannot tell which entry an item is about; `by_box` has the same limit. `box decisions --json` does give `dir` and `path`.

**Impact:** a consumer that counts open work, or that closes a finding when it is no longer listed, acts on a number that is too low.

**Fix (proposal):** new keys only, so `schema_version` stays 2 (the read contract in `knowledge/adr`):
- `box --json`: a count `unparsed` on each collection beside `unread`, and an item with a text `problem` for a folder that cannot be read, that has entries and no readme, or that is a dangling symlink.
- `box decisions --json` and `box timeline --json`: `unparsed` and `unread`, in the shape that `list` gives. The loader already holds these documents, with `meta: None` (`Doc` in `src/librarian/lifecycle/timeline/load.rs`); a file of a box that has no entry front matter on purpose must not count.
- `box timeline --json`: the full address of the collection on each item.
- `box list`: name a dangling entry in `unread`.

**Not measured:** how often these states occur in real boxes.

## Fix provenance

- **SHA:** `6900f134b7d9da68f21f66faf07f48b7bd0f56d0` (`experiments`)
- **patch-id:** `a0656bf638c2316e714a62d2317ed8e8979760d8`

## Closed

Fixed by 6900f134b, 018adf075, eb8dff44d and 2fb6538bd, tests in a6b40fea1, merged as 2840f73c6. 6900f134b alone is wrong: it put a dangling entry in `unread`, and `edit --tag` beside one dropped the tags; 018adf075 corrects it.

Every state of the table is named. Also named: a folder whose name is no key (`boxes[].problem` only, it has no address), a linked folder, and an unreadable `docs/boxes`, which is a refusal. `by_box` keeps its meaning; `address` and `by_address` are new. New keys only, `schema_version` stays 2.

Verified: 3152 targeted tests, 34 deliberate defects caught, a run of the binary on a throwaway repository. This repository gives no finding. The text answers of `box decisions` and `box timeline` still do not say what was not read; only their JSON does. The full gate has not run on the merge.
