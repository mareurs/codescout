"""Report the `sweep` and `meta` entries of this box that break the rules of its readme.

    codescout box <address> check

Runs after the core check. Reads every `sweep` and `meta` entry and prints one line per finding,
`<key>: <what is wrong>`:
  - a `sweep` whose `next_sweep_due` is missing or is not `YYYY-MM-DD`;
  - a `sweep` whose body holds no detector trust table (a line that starts `| Detector`);
  - a `meta` whose body has no `**Verdict:**` line with a word of the vocabulary.
Exit 0 when nothing is found, 1 when there are findings, 2 on `NOT DONE — <reason>` (the box cannot be read).
The verb writes nothing.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
VERDICTS = ("hit", "miss", "false-positive-pattern", "proposal", "promoted", "wontfix")
DUE = re.compile(r"^next_sweep_due:[ \t]*['\"]?(\d{4}-\d{2}-\d{2})['\"]?[ \t]*$", re.MULTILINE)
TABLE = re.compile(r"^\|[ \t]*Detector\b", re.MULTILINE)
VERDICT = re.compile(r"^\*\*Verdict:\*\*[ \t]*`?([A-Za-z-]+)`?", re.MULTILINE)


def findings_of(entry, body):
    """The findings for one `sweep` or `meta` entry whose file text is `body`."""
    out = []
    key = entry["key"]
    if entry.get("kind") == "sweep":
        if not DUE.search(body):
            out.append(f"{key}: `next_sweep_due` is missing or is not YYYY-MM-DD")
        if not TABLE.search(body):
            out.append(f"{key}: the body holds no detector trust table")
    else:
        verdict = VERDICT.search(body)
        if not verdict or verdict.group(1) not in VERDICTS:
            out.append(f"{key}: has no `**Verdict:**` line with one of {', '.join(VERDICTS)}")
    return out


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    if args:
        print(f"{REFUSAL}check takes no arguments, and `{args[0]}` was given")
        return 2
    box = codescout.box.key()
    root = os.environ.get("CODESCOUT_PROJECT", ".")
    where = ["--project", root] if os.environ.get("CODESCOUT_PROJECT") else []
    try:
        answer = codescout.run("box", *where, box, "list", "--json")
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        print(f"{REFUSAL}`codescout box {box} list --json` returned no `entries` list")
        return 2
    found = []
    for entry in entries:
        if entry.get("kind") not in ("sweep", "meta"):
            continue
        try:
            with open(os.path.join(root, entry["path"]), encoding="utf-8") as f:
                body = f.read()
        except OSError as e:
            print(f"{REFUSAL}cannot read {entry.get('path')}: {e}")
            return 2
        found.extend(findings_of(entry, body))
    print("\n".join(found))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
