---
kind: entry
status: inbox
title: 'changing an anchored file takes two box verbs that nothing ties together: reaffirm --anchor clears the suspect flag with no amendment written, and edit has no way to append a section'
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
session: 8ad21061-c9f3-4a3a-8d6a-8f7d4017da16
severity: low
status_since: 2026-11-23
tool: box adr reaffirm
---

Seen 2026-11-23, in the adr box. I added a marker to `scripts/in-canon-ns.sh`, which the decision "The gate may run at one constant path in nested namespaces through scripts/in-canon-ns.sh, as an opt-in" anchors. `codescout box adr decisions` then listed it as suspect (`anchor scripts/in-canon-ns.sh changed`). The readme says what to do: a change that keeps the decision in force is a dated paragraph under `## Amendments`; "Add the heading with `edit`, then `reaffirm --anchor`". Two things went wrong at that step. (1) `edit` has only `--old/--new`, so adding a section at the end of the body means quoting the last sentence of a long body exactly. My quote had a word too many ("or someone proposes" for "; someone proposes"), the edit was refused with "read the entry and copy the text to replace exactly" (my own pipeline hid the refusal), and nothing was written. (2) `reaffirm --anchor scripts/in-canon-ns.sh` in the next call succeeded all the same: the staged diff held only the new sha256 of the anchor and a `confirmed` log line, with no amendment. The suspect flag was cleared by a call that skipped the very paragraph the readme says belongs with it. I saw it only because I read the staged diff before the commit. Wanted: a verb `amend <entry> --text reason -` that creates the `## Amendments` heading if it is absent, adds the dated paragraph, re-hashes the anchors and logs it in one step; or `reaffirm --anchor` that refuses while an anchor changed and no amendment text is given, unless a flag says it is only a check; and an append mode of `edit`, so that adding a section needs no quote of the old text.

## Measurement (2026-11-23, door view, friction-probe.py --rows door)

Box `edit` verb, all boxes, retained window: 177 calls, 20 refusals (11%), of which 7 are `old_string` was not found in the entry (4% of calls), in 2 conversations; one is this entry's own session, so one independent conversation. The other 13 are key refusals (`fields` is not a key of `edit`: 6; empty `title` and `fields`: 2; a write lock: 1; others). Not known: how many of the 7 were an append at the end of a body. Too thin to design `edit --append` from; re-count when more sessions use `edit` on anchored decisions. The counts are from SQL on the stored error text (`exit code 2: ...`), not from command_exit; the 13 non-body refusals were listed from the top 12 messages only.

## Seen again, 2026-11-27 (the probes move)

I edited `docs/boxes/runtime/probes/readme.md`, which seven laws anchor. `codescout box knowledge/laws decisions` then listed them as suspect. `reaffirm` refused each one with "the file differs from HEAD (staged or unstaged changes); commit it first, so that the hash matches committed code". I had run it in a loop over eight entries, so it failed eight times with the same text.

The order is edit, commit, reaffirm, commit. Nothing says so when the file is edited: the notice shown after the edit lists the titles of the anchored entries and does not say that they become suspect or what comes next.

Cost: 9 failed `call:box knowledge/laws/reaffirm` rows in one session.

Idea: end the edit-time notice with the order, or let `reaffirm` hash a staged file.

## Partly fixed, 2026-11-28 (7e7490737)

`decisions` now ends with one line when an entry is suspect for a changed anchor: "next, for a changed anchor: commit the file, then codescout box <box> reaffirm <entry> --anchor <file>". It covers the 2026-11-27 recurrence (reaffirm refused eight times before the commit). A gone anchor gets no line.

Still open: `reaffirm --anchor` clears the flag with no `## Amendments` paragraph; `edit` has no append mode; there is no `amend` verb. The anchored-entries block shown at an edit is unchanged, because it also fires on reads. The line was tested, not read in a live run of the installed binary.

## Evidence (auto)

- row 424593 · call:box adr/edit · - · 2026-11-23 08:58:14.022 · exit code 2: in entry `<project>/docs/boxes/knowledge/adr/2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces.md` of box `adr` (line 1 of its body is line 1

## Now

Replayed on 2026-12-10 in a temporary Git repository. The next-step line from the partial fix sent `--anchor <file>` after one target changed. Following it removed the other stored anchor, because `--anchor` replaces the whole list. See [[2026-12-10-box-decisions-suggests-replacing-all-anchors-to-refresh-one]].

The changed-anchor hint and the inherited ADR guide now send plain `reaffirm <entry>` after the anchor change is committed. In the rebuilt CLI the advertised call preserved both targets, and a later change to the second target was detected. The full gate passed. Commit `d1709f159f49b9f211934c0532c668d9e99c8271`, stable patch-id `aa85ec7a6147fa62db984a35884f2e3ce9e5bcc9`.

The amendment and append workflow from the original report is a separate issue. The guidance fix was verified locally.

On 2026-12-11, a moved-anchor replay in a repository with `one/adr` and `two/adr` exposed another guidance failure. The former `heal --dry-run` command used the ambiguous name `adr`. `check` now points to the repair preview for the exact collection and `heal` prints its full address with every target to keep. The emitted command moved one anchor and preserved the other. The full gate passed. See [[2026-12-11-adr-heal-prints-an-ambiguous-collection-name-in-the-anchor]]. Commit `f06a1dfe77be2007248f7279765d41a0f6b0fad8`, stable patch-id `696d6ba8bf04bb7f7589bcb69c0c70764e99bdb8`.

On 2026-12-18, 56acc0d49 made the decisions hint for a changed anchor name `reaffirm <entry> --text reason -`, which records what changed, dated, under Reaffirmed. Still open: `edit` has no append mode.

On 2026-12-25, 9677cd456 made the help of `reaffirm` say to commit the anchored files first. Measured since 2026-12-15 in one repository: 40 refusals of an anchor that differs from HEAD, 37 of them `reaffirm`; 20 of 21 sessions had read `help reaffirm` before the refusal, and it did not name the order. The rule itself stays. Installed on 2026-12-25 12:16 (build of d1ecb398c); count the refusals again on 2027-01-01.

Still open: the help of `add` does not name the order (3 of the 40), and `edit` has no append mode.
