---
kind: entry
status: open
title: 'commit: new-entries commits an entry while its collection readme is untracked, so git history holds entries before their collection'
anchors:
- src/cli/boxes/commit.rs#commit_new_entries sha256:00d3e442425183dd2f6367536ae347589fd446ab6fcfbbfe7d904bef46780afd
created: 2026-11-27
entry_kind: bug
log:
- '2026-11-27 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-27
---

**Summary:** `codescout box <coll> add` in a collection with `commit: new-entries` commits the new entry even when the collection readme (and the box readme) are not yet in git. `box new` prints a commit line but commits nothing, so an agent that does not run that line gets a history where entries precede the collection that defines them. Reported by a peer session in another repository (extended-crawler).

**Symptom:** In `/home/marius/work/stefanini/invest-europe/extended-crawler` (branch `marius-refactor`): `git log --diff-filter=A -- docs/boxes/extraction-eval/test-runs/readme.md` gives `d527060 2026-11-27 17:40:26`, while the entry `docs/boxes/extraction-eval/test-runs/2026-11-27-16446d29-*` was added by `1dddb71 2026-11-27 16:01:41` ("docs(trackers): extraction-eval/test-runs: add filed 1 entry"). The first probe entry landed in `e595bad`, also before `d527060`.

**Reproduction:** `codescout box new <template> b/c --title T` and do not run the printed commit line; then `codescout box b/c add --title X` in a collection whose readme says `commit: new-entries`. Not yet reproduced in codescout on HEAD 566e2f37d.

**Root cause:** not measured. Candidate: `commit_new_entries` (`src/cli/boxes/commit.rs`) stages only the paths the verb created and does not check that the collection readme is tracked.

**Evidence:** the git log lines above, read in the peer repository on 2026-11-27.

**Fix:** open. Either `add` refuses (or warns) while the collection readme is untracked, or the commit step includes the untracked readme(s) of the collection and box.

**Tests added:** none.

**Resume:** reproduce in a temp repository, then choose refuse vs include.
