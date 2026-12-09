---
kind: entry
status: done
title: Re-running the verification after compaction found what re-reading the summary structurally could not
closed: 2026-08-27
created: 2026-08-27
entry_kind: win
status_since: 2026-08-27
archived: 2026-12-01
---

## W-23 — Re-running the verification after compaction found what re-reading the summary structurally could not

**Observed:** 2026-08-27, first action of a session resumed from compaction on
the blast-radius stream.

**Pattern:** On resuming a finished work stream, **re-run the verification
rather than quoting its recorded result** — even when the record is detailed,
recent, and correct.

**Why it is not merely belt-and-braces.** A record carries *claims* and their
*verification status*. It cannot carry properties of the **substrate the
verification ran on**, because those were never the subject of any claim. So
there is a class of defect no amount of summary fidelity preserves, and
re-execution is the only thing that surfaces it.

That is exactly what happened. The compaction summary said: *gates exit 0, 36
runs pooled, $12.34, both repos clean.* Every word true, and all of it
reproduced on demand. None of it could have revealed that the entire evidence
base was sitting on **tmpfs** and would not survive a reboot ([[knowledge-log-prompt-surface-measurement-session-log:F-31]]). The fact
was not omitted from the summary — it was not the kind of thing a summary has a
slot for.

**Counterfactual, and it is concrete.** Resuming by quoting the summary is the
*intended* use of a compaction summary, and it would have reported a correct,
green, fully-consistent state. The evidence would have stayed on tmpfs until the
next reboot took 36 paid runs and 16 preserved transcripts. The first symptom
would have arrived in some later session as an unreproducible published figure,
with no way left to tell whether the number or the evidence had been wrong —
and by then the arm-level supports, the transcripts behind the `symbols`-usage
finding, and the excluded-round provenance would all be gone. I only looked at
the filesystem because re-running `gates_blast.py` put me on the path it reads.

**Cheap, too.** The re-verification was `$0` — a local scorer over logs already
on disk — against a loss that was unrecoverable at any price. That asymmetry is
the whole argument: re-execution is nearly free exactly when the record is
about finished work, which is when the temptation to quote it is highest.

**Confirming data points:**
1. [[knowledge-log-prompt-surface-measurement-session-log:F-31]], this session — tmpfs exposure found by re-running rather than
   re-reading.
2. Pending: a second resume where re-execution surfaces something the record
   had no slot for.

**Impact:** high — the defect it caught was silent, total and unrecoverable.

**Promote-when:** a second datapoint. At two, promote to the `eval-design`
memory as *"resuming a finished stream: re-run the verification, never quote
it — a record cannot carry properties of the substrate it ran on."*

**Status:** validated — single datapoint, defect caught and closed.

**Valid:** dated 2026-08-27

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-31]], same session — this win is that entry's counterfactual,
not independent evidence of the pattern.

**Index row:** | W-23 | Re-running the verification after compaction found what re-reading the summary structurally could not | validated |
