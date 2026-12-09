---
kind: entry
status: done
title: The evidence behind every published number was sitting on tmpfs, and the fix that was supposed to protect it only ever guarded one of two mechanisms
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-31 — The evidence behind every published number was sitting on tmpfs, and the fix that was supposed to protect it only ever guarded one of two mechanisms

**Observed:** 2026-08-27, resuming the blast-radius stream after a compaction.
Rather than quote the compaction summary's numbers, I re-ran
`gates_blast.py --logs /tmp/blast-pilot/POOLED-n`. It reproduced the published
table exactly. Then I looked at the filesystem it had just read.

**When:** First action of a resumed session, re-verifying a finished result
before reporting state. No task depended on the answer.

**Expected:** `run_pilot.sh`'s header says round dirs are never deleted — that
is [[knowledge-log-prompt-surface-measurement-session-log:F-1]]'s remedy, written after *"a fixed output path destroyed the evidence
behind a headline figure"*. Every round since has had its own timestamped
directory and nothing has ever been removed. So: evidence safe.

**Got:** `findmnt /tmp` → **tmpfs**, RAM-backed, 63 G. `/tmp/blast-pilot` held
5.2 MB — 36 scored runs, 32 `.log` files, 16 preserved Claude Code session
transcript dirs, the two deliberately-excluded rounds, and `POOLED-n` — all of
it one reboot from gone. **$11.34 of paid, unrepeatable runs**, and the sole
evidence base for `RESULTS.md`.

Nothing in either repo would have reported the loss. `RESULTS.md` cites
*numbers*, never the logs behind them, so it stays readable and confident with
its evidence deleted; `gates_blast.py` on an empty root fails with "no logs",
which reads as a path typo, not as data loss. The first symptom would have been
a future session unable to reproduce a published figure and unable to tell
whether the number or the evidence was wrong.

**Probable cause — and this is the transferable part.** [[knowledge-log-prompt-surface-measurement-session-log:F-1]]'s remedy was named
after its **mechanism** (a fixed output path, fixed by timestamping and never
deleting) rather than after its **failure class** (*the evidence disappears*).
Two mechanisms produce that class here: the script deleting it, and the
substrate deleting it. The remedy addressed the first and never prompted anyone
to look for the second, because a mitigation named after its mechanism reads as
complete the moment that mechanism is closed. Six rounds ran under a rule
everybody believed was protecting them.

**Fix:** archived to `~/.local/share/prompt-tdd-evidence/blast-pilot` (btrfs,
230 G free) with a `PROVENANCE.md` recording what may and may not be pooled and
how to re-score. `run_pilot.sh` now defaults `OUT` there
(`BLAST_PILOT_OUT` / `--out` still override), so the next round does not
recreate the exposure; the two path *defaults* (`gates_blast.py --logs`,
`bucket_breakdown.py:P`) and the prose citations were repointed in the same
commit. `prompt-engineering:7424ab26`, patch-id `23d6cef558e8cb1b`.

**Verified by re-running the gates against the COPY**, not by comparing `du` —
identical arm means, `TOTAL $11.3378`, exit 0, and `bucket_breakdown.py`
reproduces the published per-bucket table. A copy that scores the same is the
only check that means anything; matching byte counts would have passed even if
the copy were unreadable by the scorer.

One defect in the rescue, worth naming because it is funny and it is a class:
`cp -a` faithfully preserved `latest` as an **absolute symlink back into
`/tmp`** — the archive's own pointer led straight to the volatile directory it
had just been rescued from. Repointed relative. *A copy made for durability can
carry a pointer that defeats it, and `du` cannot see that either.*

**Severity:** high — silent, total, unrecoverable loss of the evidence base for
a published result, with no surface anywhere that would have announced it.

**Status:** fixed-verified — the exposure is closed for this round (archived)
and for future rounds (`OUT` default). What remains open is the general lesson,
which is why [[knowledge-log-prompt-surface-measurement-session-log:W-23]] is written separately.

**Valid:** dated 2026-08-27

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-1]], same ledger — this is that entry's unguarded second
mechanism, not an independent finding.

**Index row:** | F-31 | The evidence behind every published number sat on tmpfs; F-1's fix guarded one of the two mechanisms that delete it | fixed-verified |
