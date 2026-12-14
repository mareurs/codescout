"""Mechanical grader v4 for the context-miner eval (run 3; v3 plus absolute paths of this checkout): does each quote of a brief occur at its citation?

Usage (run from the repository root):
    codescout py <this file> RUNS.json            grade runs
    codescout py <this file> --controls CONTROLS.json   check the grader against its controls (exit 1 on a mismatch)

RUNS.json is a list of {"item", "arm", "brief"}. Stdout is one JSON object per run.

What it grades, per Evidence bullet (a line that starts with "-", "*" or "1." in the Evidence section):
  - quotes: every double-quoted string of 10 characters or more, after `\\"` is unescaped;
  - cites: `[[key]]` (a box entry file under docs/boxes), `memory:<topic>` (a file under .codescout/memories),
    and every path that ends in a known extension, with an optional `:N` or `:N-M`;
  - the bullet is OK when it has at least one quote, at least one resolved cite, and every quote occurs in the
    normalized text of the resolved cites of that bullet. A `path:N` cite reads lines N-3 to M+3; a path with no
    line reads the whole file.
  - the bullet is NO_QUOTE (no quote of 10 characters or more), UNRESOLVED (no cite could be read, for example an
    abbreviated `[[2026-12-08-...]]`) or BAD (a quote is not in the cited text).
Normalization (fixed before the run): strip a leading comment marker from each line (`//!`, `///`, `//`, `#`, `*`,
`--`), join the lines with one space, collapse whitespace. Nothing else is stripped: a paraphrase fails.

The script reports COVERAGE (bullets OK, NO_QUOTE, UNRESOLVED, BAD) next to the rate, so a grader that
reads little cannot pass as a grader that reads much. It does not grade whether the answer is correct or
whether Known names the right key: a human does that against the sealed truth table.
"""

import glob
import json
import os
import re
import sys

COMMENT = re.compile(r"^\s*(?://[/!]?|#+|\*|--)\s?")
PATH = re.compile(r"(?<![\w/.\[-])((?:[\w.-]+/)*[\w.-]+\.(?:rs|md|mjs|py|toml|json|jsonl|sh|txt|yml|yaml|ts|js))(?::(\d+)(?:-(\d+))?)?")
KEY = re.compile(r"\[\[([^\]|]+)(?:\|[^\]]*)?\]\]")
MEMORY = re.compile(r"memory:([\w/-]+)")
QUOTE = re.compile(r'"((?:[^"\\]|\\.)+)"')
LABELS = ("Known", "Contradictions", "Not searched / empty", "Filed")


def norm(lines):
    out = [COMMENT.sub("", ln) for ln in lines]
    return re.sub(r"\s+", " ", " ".join(out)).strip()


def read_lines(path):
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read().splitlines()


def evidence_bullets(brief):
    out, on = [], False
    for ln in brief.splitlines():
        if re.match(r"^\s*Evidence\s*:", ln):
            on = True
            rest = re.sub(r"^\s*Evidence\s*:\s*", "", ln)
            if re.match(r"^[-*]\s|^\d+\.\s", rest):
                out.append(rest)
            continue
        if on and any(re.match(r"^\s*%s\s*:" % re.escape(lb), ln) for lb in LABELS):
            break
        if on and re.match(r"^\s*(?:[-*]|\d+\.)\s", ln):
            out.append(ln.strip())
    return out


def resolve(bullet):
    """Return a list of normalized texts, one per cite that could be read."""
    texts = []
    for m in KEY.finditer(bullet):
        key = m.group(1)
        if "..." in key:
            continue
        files = glob.glob("docs/boxes/**/%s.md" % key, recursive=True)
        if files:
            texts.append(norm(read_lines(files[0])))
    for m in MEMORY.finditer(bullet):
        files = [f for f in glob.glob(".codescout/memories/**/%s.md" % m.group(1), recursive=True) if "/.history/" not in f]
        if files:
            texts.append(norm(read_lines(files[0])))
    for m in PATH.finditer(bullet):
        path = m.group(1)
        try:
            lines = read_lines(path)
        except OSError:
            continue
        if m.group(2):
            a = int(m.group(2))
            b = int(m.group(3) or a)
            lines = lines[max(0, a - 1 - 3): b + 3]
        texts.append(norm(lines))
    return texts


def grade_bullet(bullet):
    bullet = bullet.replace(os.getcwd() + "/", "")  # an absolute path of this checkout reads as a relative one
    quotes = [q.replace('\\"', '"') for q in QUOTE.findall(bullet)]
    quotes = [q for q in quotes if len(q.strip()) >= 10]
    if not quotes:
        return "NO_QUOTE"
    texts = resolve(bullet)
    if not texts:
        return "UNRESOLVED"
    union = " ".join(texts)
    return "OK" if all(norm([q]) in union for q in quotes) else "BAD"


def grade(run):
    brief = run.get("brief", "")
    bullets = evidence_bullets(brief)
    grades = [grade_bullet(b) for b in bullets]
    known = re.search(r"^\s*Known\s*:\s*(.*)$", brief, re.M)

    def has(label):
        return re.search(r"^\s*%s\s*:" % re.escape(label), brief, re.M) is not None

    return {
        "item": run.get("item"),
        "arm": run.get("arm"),
        "bullets": len(bullets),
        "ok": grades.count("OK"),
        "no_quote": grades.count("NO_QUOTE"),
        "unresolved": grades.count("UNRESOLVED"),
        "bad": grades.count("BAD"),
        "grades": grades,
        "known_line": known.group(1).strip() if known else None,
        "has_not_searched": has("Not searched / empty"),
        "has_filed": has("Filed"),
        "brief_bytes": len(brief.encode("utf-8")),
    }


def controls(path):
    with open(path, encoding="utf-8") as fh:
        cases = json.load(fh)
    bad = 0
    for case in cases:
        got = grade_bullet(case["bullet"].replace("@CWD@", os.getcwd()))
        status = "ok " if got == case["expect"] else "MISMATCH"
        bad += got != case["expect"]
        print("%s %-10s want %-10s %s" % (status, got, case["expect"], case["name"]))
    return 1 if bad else 0


def main(argv):
    if len(argv) == 3 and argv[1] == "--controls":
        return controls(argv[2])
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
