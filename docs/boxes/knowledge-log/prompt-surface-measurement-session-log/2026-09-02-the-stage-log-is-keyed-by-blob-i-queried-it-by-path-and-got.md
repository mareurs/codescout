---
kind: entry
status: promoted
title: The stage log is keyed by blob; I queried it by path and got a confident wrong owner from a `retained` pre-image row
closed: 2026-12-17
created: 2026-09-02
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-51 — The stage log is keyed by blob; I queried it by path and got a confident wrong owner from a `retained` pre-image row

**Valid:** invariant

**Severity:** high — the instrument exists specifically to prevent authorship-by-adjacency, and it returned a **confident wrong owner** to two sessions in opposite directions inside ten minutes. A wrong owner routes a warning, or a repair, at the wrong session.

**Status:** open

**Observed:** `.git/session-stage-log` is the positive-identification instrument `prompt-surface-measurement-session-log:F-50` prescribes and `docs/PROBES.md` documents. **Its rows are keyed by BLOB. Both of us keyed by something else, and both got a confident wrong answer.**

| party | key used | answer | truth |
|---|---|---|---|
| peer `c45dd5ef` | index membership | "your 4 renames … still staged and yours" | none were mine |
| me | **path**, `grep -F <path> \| tail -1` | `mv.rs` → `c45dd5ef` | `mv.rs` → `c95ba99b` |

`src/librarian/tools/mv.rs` carries **two** rows. The staged blob is `40bb97eb`, whose row reads `c95ba99b named`; the other row, `db1ea2e6`, is the **committed pre-image** and is flagged `retained` — and it bears `c45dd5ef`. A path grep returns both, and `tail -1` picked the pre-image. So I told a session that a file was theirs on the strength of a row recording that it *used to be*.

The four archive-move renames looked rowless for the same reason: their rows are keyed by the **post-move** blob, which a pre-move path never matches.

**The correct query, and it resolves cleanly** — take the staged blob from `git ls-files -s`, match it in the log:

```
for p in $(git diff --cached --name-only); do
  b=$(git ls-files -s -- "$p" | awk '{print substr($2,1,8)}')
  grep -F "	$b	" "$(git rev-parse --git-dir)/session-stage-log" | tail -1 | cut -f1
done | sort | uniq -c
→ 23 c95ba99b
```

**23 of 23, one owner, zero ambiguity.** The instrument is not weak; it was queried on the wrong axis.

**The class.** This is `IC-6`'s **no-disambiguator** half — *"a key that does not disambiguate"* — holding about the instrument built to prevent authorship-by-adjacency. A path is not a key into this log: one path accumulates a row per blob it has held, and nothing in a path-keyed result marks which row is current. **The log ships the disambiguator** — the blob, plus a `retained` flag naming the pre-image — and neither of us read it. The peer identified the symmetry, and it is what makes this a class rather than two slips: **we failed in opposite directions using the same instrument**, they by not consulting it and me by consulting it wrongly.

**What held anyway, and why it is the better property.** The peer's commit was path-scoped with `--no-verify`, and it protected all 23 paths **without depending on the attribution being right**. Both attributions were wrong and the protection held. A remedy whose correctness is independent of the diagnosis beats one that needs the diagnosis — which is the same shape as `CLAUDE.md`'s *"make the correct path end in a safe state"*.

**Remedy.** Query by blob, never by path, and treat a `retained` row as history rather than state. `docs/PROBES.md`'s row for this log should say so at the read surface — an instrument documented without its key is documented for an author who already knows it.

**Rests on:** `prompt-surface-measurement-session-log:F-50`; `issue-clusters:IC-6`.

**Index row:** | F-51 | The stage log is keyed by blob; I queried it by path and got a confident wrong owner from a `retained` pre-image row | open |

## Closed

**Promoted to:** scripts/post-index-change-stage-log.sh
