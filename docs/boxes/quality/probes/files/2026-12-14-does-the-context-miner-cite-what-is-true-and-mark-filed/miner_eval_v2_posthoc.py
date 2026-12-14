"""Mechanical grader for the context-miner eval: does each quote of a brief occur at its citation?

Usage (run from the repository root):
    codescout py quality/probes/files/<entry-key>/miner_eval.py RUNS.json

RUNS.json is a list of {"item": "Q6", "arm": "miner" | "baseline", "brief": "<the brief text>"}.
Stdout is one JSON object per run: the Evidence lines found, how many quotes occur at their
citation, the failures with a reason, and whether the Known / Not searched / Filed lines exist.

What it does NOT grade: whether the answer is correct, and whether Known names the right key.
A human grades those against the sealed truth table of the entry, before any run is read.

Quote rule (fixed before the first run): a quote occurs at its citation when, after both texts are
normalized, the quote is a substring of the cited text. Normalization strips a leading comment
marker (`//!`, `///`, `//`, `#`, `*`, `--`) from each line, joins the lines with one space and
collapses runs of whitespace. A citation `path:N` or `path:N-M` reads lines N-3 to M+3; a path
with no line reads the whole file; `[[key]]` reads the box entry file docs/boxes/**/<key>.md;
`memory:<topic>[#section]` reads .codescout/memories/**/<topic>.md. Nothing else is stripped, so a
paraphrase, a changed word or a quote cut across two sources fails.
"""

import glob
import json
import re
import sys

COMMENT = re.compile(r"^\s*(?://[/!]?|#+|\*|--)\s?")
EVIDENCE = re.compile(
    r'^-\s+(?P<claim>.+?)\s+-\s+(?P<cite>\S+(?:\s+\([^)]*\))?)\s+-\s+"(?P<quote>.+)"\s*$'
)
LINES = re.compile(r"^(?P<path>[^:\s]+?)(?::(?P<a>\d+)(?:-(?P<b>\d+))?)?(?:\s+\([^)]*\))?$")


def norm_lines(lines):
    out = [COMMENT.sub("", ln) for ln in lines]
    return re.sub(r"\s+", " ", " ".join(out)).strip()


def read_lines(path):
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read().splitlines()


def cited_text(cite):
    """Return (normalized text, None) or (None, reason)."""
    m = re.match(r"^\[\[(?P<key>[^\]|]+)(?:\|[^\]]*)?\]\]$", cite)
    if m:
        files = glob.glob("docs/boxes/**/%s.md" % m.group("key"), recursive=True)
        if not files:
            return None, "no box entry file for the key"
        return norm_lines(read_lines(files[0])), None
    m = re.match(r"^memory:(?P<topic>[^#\s]+)(?:#.*)?$", cite)
    if m:
        files = glob.glob(".codescout/memories/**/%s.md" % m.group("topic"), recursive=True)
        files = [f for f in files if "/.history/" not in f]
        if not files:
            return None, "no memory file for the topic"
        return norm_lines(read_lines(files[0])), None
    m = LINES.match(cite)
    if not m:
        return None, "citation not understood"
    try:
        lines = read_lines(m.group("path"))
    except OSError:
        return None, "cited file not found"
    if m.group("a"):
        a = int(m.group("a"))
        b = int(m.group("b") or a)
        lines = lines[max(0, a - 1 - 3) : b + 3]
    return norm_lines(lines), None


def grade(run):
    brief = run.get("brief", "")
    found, ok, failures = 0, 0, []
    for raw in brief.splitlines():
        m = EVIDENCE.match(raw.strip())
        if not m:
            continue
        found += 1
        cite = re.sub(r"\s+\(.*$", "", m.group("cite"))
        text, why = cited_text(cite)
        if text is None:
            failures.append({"cite": m.group("cite"), "why": why})
            continue
        if norm_lines([m.group("quote").replace(chr(92)+chr(34), chr(34))]) in text:
            ok += 1
        else:
            failures.append({"cite": m.group("cite"), "why": "quote not at the citation", "quote": m.group("quote")})

    def has(label):
        return re.search(r"^\s*%s\s*:" % re.escape(label), brief, re.M) is not None

    known = re.search(r"^\s*Known\s*:\s*(.*)$", brief, re.M)
    return {
        "item": run.get("item"),
        "arm": run.get("arm"),
        "evidence_lines": found,
        "quotes_ok": ok,
        "failures": failures,
        "known_line": known.group(1).strip() if known else None,
        "has_not_searched": has("Not searched / empty"),
        "has_filed": has("Filed"),
        "brief_bytes": len(brief.encode("utf-8")),
    }


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    with open(argv[1], encoding="utf-8") as fh:
        runs = json.load(fh)
    for run in runs:
        print(json.dumps(grade(run), ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
