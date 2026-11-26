---
kind: entry
status: open
title: Probes live in runtime/probes as script and entry, so docs/PROBES.md stops growing
created: 2026-11-26
entry_kind: idea
log:
- '2026-11-26 open created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-26 edited:title codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: operator, 2026-11-27
status_since: 2026-11-26
when: now
---

**What:** `runtime/probes` holds every probe of the repository, whatever its domain (a topic names the domain): the script and an entry that says what it measures, how to run it and what it does not check. A probe is a script that measures; it is not a box verb. `docs/PROBES.md` is split into batches and ends as a short pointer.

**Why it matters:** `docs/PROBES.md` is 316 lines and grows with every probe (last edited 2026-11-26 for `probe_ack_gates`). Its 39 standalone-script rows hold 1 to 7 KB each, and the page cannot be searched by meaning or read one probe at a time. A box entry can.

**What exists today (checked 2026-11-27):**
- 39 script rows in `docs/PROBES.md`; every script exists. 46 files match `scripts/probe*`.
- A box verb is `<verb>.py` only, runs through `codescout py`, writes only through the door and needs a test in its box folder. None of the 29 `scripts/probe*.py` imports `codescout`. 13 tests `tests/test_probe_*.py` load their script from `scripts/`.
- Five probes are shell: `mutation-probe.sh`, `stale-servers.sh`, `peer-sessions.sh`, `sweep-bm25-boost.sh`, `post-index-change-stage-log.sh`. `bundled/file-provenance.py` (159 citations) and `bundled/attribute-red.py` (48) are cited by path from hooks and plugins.
- Audit of 2026-11-27 (citations outside archive and research documents only): `probe-double-frontmatter` (run: 0 files found), `probe_import_rename_density` and `probe_string_dispatch` (one-off measurements) are retired. `probe_dependency_vectors` stays: the memory `eval-design` cites it. `probe-chunk-coord-drift` has 0 citations and is alive: run on 2026-11-27 it found 152 of 7747 chunks with drift.

**What is missing:**
- Decided 2026-11-27: one collection, `runtime/probes`, is the default home of a probe (the root box is the default). A script is a file attached to its entry (`files/<entry-key>/`) and is no verb.
- The batches: 0 rules and lookup table, 1 hooks and gates, 2 tool and guide use, 3 retrieval and LSP, 4 provenance and sessions, 5 ledger and document health, 6 infrastructure, 7 librarian scans, skills and cross-repo rows, 8 deletions.
- The repoint of the citations of `docs/PROBES.md` (`CLAUDE.md`, an anchored entry of `knowledge/laws`) with `codescout box repoint`.

**Done 2026-11-27:** the template `probes`; `runtime/probes`, the one collection; `probe-ledger-entry-loss` and `architecture-boundary-probe` moved with their script; three probes retired. The index: `codescout box runtime/probes list`.

**Next step:** the other batches, one probe at a time: read the row, check that the script has no sibling import (`probe-backticked-count`, `probe-cluster-census` and `probe-caveat-density` load `scripts/pre-commit-ledger-counts.py`), move or retire it, repoint its test. Shell probes and `bundled/` scripts keep their place and get an entry.
