#!/usr/bin/env python3
"""Gold-question check for `codescout transcripts search`.

Reads a questions file (JSON list of {question, language, session_id, uuid8}),
runs each question through the CLI, and reports how many have the expected turn
in the top K hits.

Environment:
  CODESCOUT_BIN                the codescout binary (default: `codescout` on PATH)
  CODESCOUT_TRANSCRIPTS_DIR    the transcripts directory to search (passed through)

Usage: run.py QUESTIONS_JSON [--top 5] [--limit 10]
"""
import argparse
import json
import os
import subprocess
import sys


def search(binary, question, limit):
    out = subprocess.run(
        [binary, "transcripts", "search", question, "--limit", str(limit)],
        capture_output=True,
        text=True,
        check=False,
    )
    if out.returncode != 0:
        raise RuntimeError(f"search failed ({out.returncode}): {out.stderr.strip()[:300]}")
    return json.loads(out.stdout)


def rank_of(hits, session_id, uuid8):
    """1-based rank of the first hit that is the expected turn, else None."""
    for i, h in enumerate(hits, start=1):
        if h["session_id"].startswith(session_id) and h["uuid8"] == uuid8:
            return i
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("questions")
    ap.add_argument("--top", type=int, default=5)
    ap.add_argument("--limit", type=int, default=10)
    a = ap.parse_args()
    binary = os.environ.get("CODESCOUT_BIN", "codescout")
    questions = json.load(open(a.questions, encoding="utf-8"))
    ranks, misses, by_lang = [], [], {}
    for q in questions:
        res = search(binary, q["question"], a.limit)
        r = rank_of(res["hits"], q["session_id"], q["uuid8"])
        ranks.append(r)
        lang = by_lang.setdefault(q["language"], [0, 0])
        lang[1] += 1
        if r is not None and r <= a.top:
            lang[0] += 1
        else:
            misses.append((q["question"][:90], r, res.get("note")))
    hit = sum(1 for r in ranks if r is not None and r <= a.top)
    n = len(questions)
    mrr = sum(1.0 / r for r in ranks if r) / n
    print(f"top{a.top} = {hit}/{n} ({100.0 * hit / n:.0f}%)  MRR = {mrr:.2f}")
    for lang, (h, t) in sorted(by_lang.items()):
        print(f"  {lang}: {h}/{t}")
    for question, r, note in misses:
        print(f"MISS rank={r}: {question}" + (f"  [{note}]" if note else ""))
    sys.exit(0)


if __name__ == "__main__":
    main()
