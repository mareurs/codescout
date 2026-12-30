"""Mechanical grader v6 for the context-miner eval (from run 8): does each quote of a brief occur at its citation?

Usage (run from the repository root):
    python3 -I <this file> RUNS.json                     grade runs
    python3 -I <this file> --controls CONTROLS.json      check the grader against its controls (exit 1 on a mismatch)

The controls cite the files of the fixtures directory next to CONTROLS.json, and never a live file of the repository.
controls_v6.json holds the cases of the two changes below; v6 must pass controls.json, the controls of v5, too.

RUNS.json is a list of {"item", "arm", "brief"}. Stdout is one JSON object per run.

What it grades, per Evidence bullet (a line that starts with "-", "*" or "1." in the Evidence section):
  - quotes: every double-quoted string, after the escape backslash-quote is unescaped, cut at "..." and at the single
    character U+2026 into segments; a segment of 10 characters or more (after normalization) is a quote to check;
  - cites: [[key]] (a box entry file under docs/boxes), memory:<topic> (a file under .codescout/memories or docs/boxes/memories),
    and every path that ends in a known extension, with an optional :N or :N-M;
  - the bullet is OK when it has at least one quote segment, at least one resolved cite, and every segment occurs
    in the normalized text of the resolved cites of that bullet. A path:N cite reads lines N-3 to M+3; a path with no
    line reads the whole file.
  - the bullet is NO_QUOTE (no segment of 10 characters or more), UNRESOLVED (no cite could be read, for example an
    abbreviated [[2026-12-08-...]]), BAD_LINE (a segment is not in the cited window, but all segments occur in the whole
    of a cited file: right text, wrong line) or BAD (a segment is not in the cited files).
Normalization (fixed before the run): strip a leading comment marker from each line (//!, ///, //, #, *, --), join the
lines with one space, remove the escape backslash-quote, backticks and "**", collapse whitespace. Nothing else is
stripped: a paraphrase fails.

CHANGES against v4 (fixed before run 4, each from a false BAD seen in run 3):
  1. the escaped quote is unescaped in the cited text as well as in the quote (a Rust string literal holds it);
  2. a quote that holds "..." or U+2026 is split there; every segment of 10 characters or more must occur (any order);
  3. normalization also removes backticks and "**" on both sides (markdown emphasis is not paraphrase);
  4. BAD_LINE is new; the field "bad" counts BAD and BAD_LINE, the field "bad_line" counts BAD_LINE.

CHANGES against v5 (fixed before run 8, each from a false BAD seen in run 7; the diagnosis is in the run-7 probe entry):
  1. a cite is read from the bullet with its quoted strings removed: a path inside a quote ("... `scripts/gate.sh`") is
     text of the quote, not a cite. v5 read it as a cite and then looked for the quote in the wrong file;
  2. a bullet that says "same file", "same ADR", "same entry" (and the like) also reads the cites of the earlier
     bullets of the same brief, without their line numbers (the phrase does not say which earlier cite it means, so
     every earlier cited file may hold the quote; a quote that is in none of them stays BAD). A bullet with no cite of
     its own and no such phrase stays UNRESOLVED.
  Nothing else changes: a paraphrase, a wrong file and a wrong line still fail as in v5.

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
MEMORY_ROOTS = (".codescout/memories", "docs/boxes/memories")
QUOTE = re.compile(r'"((?:[^"\\]|\\.)+)"')
LABELS = ("Known", "Contradictions", "Not searched / empty", "Filed")
ESC = '\\"'
ELLIPSIS = re.compile(r"\.\.\.|…")
BACKREF = re.compile(r"\bsame\s+(?:file|adr|entry|doc|document|section|decision|memory|source|bug|test)\b", re.I)


def cite_source(bullet):
    """The bullet without its quoted strings: only this text can hold a cite."""
    return QUOTE.sub(" ", bullet.replace(os.getcwd() + "/", ""))


def has_cite(src):
    return bool(KEY.search(src) or MEMORY.search(src) or PATH.search(src))


def inheritable(src):
    """The cites of an earlier bullet, without their line numbers: "same ADR" names the file, not the line."""
    return re.sub(r"(\.(?:rs|md|mjs|py|toml|json|jsonl|sh|txt|yml|yaml|ts|js)):\d+(?:-\d+)?", r"\1", src)


def norm(lines):
    out = [COMMENT.sub("", ln) for ln in lines]
    text = " ".join(out).replace(ESC, '"').replace("`", "").replace("**", "")
    return re.sub(r"\s+", " ", text).strip()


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


def resolve(bullet, whole=False):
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
        files = [f for root in MEMORY_ROOTS for f in glob.glob("%s/**/%s.md" % (root, m.group(1)), recursive=True)
                 if "/.history/" not in f]
        if files:
            texts.append(norm(read_lines(files[0])))
    for m in PATH.finditer(bullet):
        path = m.group(1)
        try:
            lines = read_lines(path)
        except OSError:
            continue
        if m.group(2) and not whole:
            a = int(m.group(2))
            b = int(m.group(3) or a)
            lines = lines[max(0, a - 1 - 3): b + 3]
        texts.append(norm(lines))
    return texts


def grade_bullet(bullet, inherited=""):
    """inherited: the cite text of the earlier bullets that have one (read only after "same file" and the like)."""
    bullet = bullet.replace(os.getcwd() + "/", "")  # an absolute path of this checkout reads as a relative one
    src = cite_source(bullet)
    if inherited and BACKREF.search(src):
        src = src + " " + inherited
    segments = []
    for q in QUOTE.findall(bullet):
        for seg in ELLIPSIS.split(q.replace(ESC, '"')):
            seg = norm([seg])
            if len(seg) >= 10:
                segments.append(seg)
    if not segments:
        return "NO_QUOTE"
    texts = resolve(src)
    if not texts:
        return "UNRESOLVED"
    union = " ".join(texts)
    if all(s in union for s in segments):
        return "OK"
    whole = " ".join(resolve(src, whole=True))
    return "BAD_LINE" if all(s in whole for s in segments) else "BAD"


def grade(run):
    brief = run.get("brief", "")
    bullets = evidence_bullets(brief)
    grades, last = [], ""
    for b in bullets:
        grades.append(grade_bullet(b, last))
        own = cite_source(b)
        if has_cite(own):
            last = (last + " " + inheritable(own)).strip()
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
        "bad": grades.count("BAD") + grades.count("BAD_LINE"),
        "bad_line": grades.count("BAD_LINE"),
        "grades": grades,
        "known_line": known.group(1).strip() if known else None,
        "has_not_searched": has("Not searched / empty"),
        "has_filed": has("Filed"),
        "brief_bytes": len(brief.encode("utf-8")),
    }


def controls(path):
    with open(path, encoding="utf-8") as fh:
        cases = json.load(fh)
    os.chdir(os.path.join(os.path.dirname(os.path.abspath(path)), "fixtures"))  # resolve() reads relative to the cwd
    bad = 0
    for case in cases:
        prev = case.get("previous", "").replace("@CWD@", os.getcwd())
        got = grade_bullet(case["bullet"].replace("@CWD@", os.getcwd()), inheritable(cite_source(prev)) if prev else "")
        want = case["expect"]
        ok = got == want or (want == "BAD" and got in ("BAD", "BAD_LINE") and case.get("accept_bad_line"))
        bad += not ok
        print("%s %-10s want %-10s %s" % ("ok " if ok else "MISMATCH", got, want, case["name"]))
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
