---
kind: entry
status: done
title: Box verbs cannot edit a law's anchors, and a symbol anchor does not resolve inside a trait impl
closed: 2026-11-26
created: 2026-11-26
entry_kind: residual
log:
- '2026-11-26 open created codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
status_since: 2026-11-26
---

**What is open.** Three limits cost calls while 11 laws and gotchas were triaged after judged_kinds went live.

1. `box <box> edit` refuses `anchors` (reserved name). The only way to replace a stored anchor list is `reaffirm <entry> --anchor <target>` once per kept anchor. A dead anchor (file moved or deleted) makes plain `reaffirm` refuse, and an agent has to guess that `--anchor` replaces the list.
2. A symbol anchor does not resolve for a method inside a trait impl. `crates/codescout-embed/src/remote.rs#dimensions` and `...#impl Embedder for RemoteEmbedder/dimensions` both fail with "symbol not found in the file", although `symbols` names it `impl Embedder for RemoteEmbedder/dimensions`. The law `remoteembedder-dimensions` stays unanchored because a whole-file anchor would flag on every edit of that file.
3. `git add <directory>` of box entry files trips the shared-checkout guard ("carrying unstaged content"). Staging the files by name passes. The `git add -- <path> && git commit -- <path>` line that `reaffirm`, `edit` and `close` print names one path, so it is safe; only a directory add fails.

**Why it matters.** Item 1 is what an agent hits first when a law's file moves. Item 2 limits how narrow an anchor can be.

**Ruling needed.** For 1: say in the reaffirm refusal text that `--anchor` replaces the list (it already does) and in `box help reaffirm`. For 2: make the anchor resolver use the same name-path as `symbols`. For 3: nothing, unless the box verbs start printing a directory add.

## Closed

Item 2 was a real defect and is fixed in da27d731c: a symbol anchor found only the AST form `Type/method`, while `symbols` prints a method of a trait impl as `impl Trait for Type/method`. `symbol_text` now reads each `impl ... for Type` segment as `Type` when the name is not found as written (test RED first). The law `remoteembedder-dimensions` is anchored at `remote.rs#RemoteEmbedder/dimensions`.

Item 1 needs no change: the `reaffirm` help already says `--anchor` replaces the stored list and repairs one that does not read, and the refusal for a missing anchor file names `reaffirm <entry> --anchor <target>`. The entry overstated it: the first guess of an agent, `edit`, refuses `anchors`, but the refusal names the keys it takes. Item 3 stays as it is: only a directory `git add` trips the shared-checkout guard, and the git line that a box verb prints names one path.
