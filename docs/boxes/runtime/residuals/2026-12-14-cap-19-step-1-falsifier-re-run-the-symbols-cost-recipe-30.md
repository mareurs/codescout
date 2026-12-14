---
kind: entry
status: open
title: 'CAP-19 step 1 falsifier: re-run the symbols cost recipe 30 days after the binary with the path text ships'
created: 2026-12-14
direction: box
entry_kind: residual
log:
- '2026-12-14 open created codescout:86d4386c-de67-42ca-938c-e821f3e04ba0'
source: docs/superpowers/specs/2026-12-14-symbols-states-what-its-path-costs-design.md
status_since: 2026-12-14
---

**What is open.** CAP-19 step 1 (commit `7e9ada94a`) puts the cost of a `symbols` name search in the `path` parameter: about 30 ms on a file, 0.5 to 5 s on a directory, 3 to 8 s with no path (medians). The text ships with the next release (`./scripts/rb.sh`, run by the operator). Whether agents then choose a file path more often is not measured.

**What would close it.** 30 days after the release date, run `docs/boxes/system/recipes/files/2026-12-13-what-does-each-codescout-tool-cost-in-time-and-in-context/tool-cost.py` with its defaults. The text stays if every median of the `symbols per mode` name-search rows is inside its range. Compare the share of `symbols` calls that search a directory or the whole workspace by name: baseline 1344 of 12798 calls (10.5%), window 2026-11-14 to 2026-12-14, client `claude-code`, builds before the release. Count only calls of builds that carry the text.

**Blind spot.** The share moves for other reasons than this sentence (other fixes of the search speed, other work in the sessions). The recipe cannot tell a cold from a warm language server.
