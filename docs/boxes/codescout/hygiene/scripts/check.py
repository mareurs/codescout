"""Report what the newest `sweep` of this box lacks: the next sweep and the SessionStart hook read it.

    codescout box <address> check

Runs after the core check. Reads the newest `sweep` entry that is not `dropped` and prints one line per finding,
`<key>: <what is wrong>`:
  - its `next_sweep_due` is missing or is not `YYYY-MM-DD`;
  - its body holds no detector trust table (a line that starts `| Detector | Mode`);
Exit 0 when nothing is found, 1 when there are findings, 2 on `NOT DONE — <reason>` (the box cannot be read).
The verb writes nothing.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
DUE = re.compile(r"^next_sweep_due:[ \t]*['\"]?(\d{4}-\d{2}-\d{2})['\"]?[ \t]*$", re.MULTILINE)
TABLE = re.compile(r"^\|[ \t]*Detector[ \t]*\|[ \t]*Mode\b", re.MULTILINE)


def findings_of(entry, body):
    """The findings for one `sweep` entry whose file text is `body`."""
    out = []
    key = entry["key"]
    if not DUE.search(body):
        out.append(f"{key}: `next_sweep_due` is missing or is not YYYY-MM-DD")
    if not TABLE.search(body):
        out.append(f"{key}: the body holds no detector trust table")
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
        answer = codescout.run("box", *where, box, "list", "--all", "--json")
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        print(f"{REFUSAL}`codescout box {box} list --all --json` returned no `entries` list")
        return 2
    sweeps = [e for e in entries if e.get("kind") == "sweep" and e.get("status") != "dropped"]
    found = []
    if sweeps:
        entry = max(sweeps, key=lambda e: e["key"])
        try:
            with open(os.path.join(root, entry["path"]), encoding="utf-8") as f:
                body = f.read()
        except OSError as e:
            print(f"{REFUSAL}cannot read {entry.get('path')}: {e}")
            return 2
        found = findings_of(entry, body)
    print("\n".join(found))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
