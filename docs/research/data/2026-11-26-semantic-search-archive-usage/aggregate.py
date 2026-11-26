#!/usr/bin/env python3
"""Statistics over classified.jsonl: how agents use semantic_search around archived documents.

Run:  python3 -I aggregate.py classified.jsonl
Drops duplicates (the same transcript copied into two profiles; `duplicate_of` set)
and the session that ran the analysis (`this_session`).
"""
import collections, json, sys

rows = [json.loads(l) for l in open(sys.argv[1])]
recs = [r for r in rows if r["duplicate_of"] is None and not r["this_session"]]
C = collections.Counter
full = [r for r in recs if r["mode"] == "full"]
arch = [r for r in recs if r["n_archive"] > 0]

print("rows", len(rows), "| kept", len(recs), "| sessions", len({r["session"] for r in recs}))
print("mode", dict(C(r["mode"] for r in recs)))
print("need", dict(C(r["need"] for r in recs)))
print("wanted_archived", dict(C(r["wanted_archived"] for r in recs)))
print("full calls", len(full), "| with archive hits", sum(r["n_archive"] > 0 for r in full),
      "| zero results", sum(r["n_results"] == 0 for r in full))
print("archive-hit calls", len(arch), "| used", dict(C(r["archive_used"] for r in arch)),
      "| misled", dict(C(r["archive_misled"] for r in arch)))
print("followup_for_history", dict(C(r["followup_for_history"] for r in recs)))
for r in recs:
    if r["wanted_archived"] == "yes":
        print("wanted_archived=yes:", r["id"], r["session"][:8], r["query"][:70], "|", r["evidence"])
