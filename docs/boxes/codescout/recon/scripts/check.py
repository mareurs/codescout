"""Report the `lesson` entries of this box that break the rules of its readme.

    codescout box <address> check

Runs after the core check. Reads every open `lesson` entry and prints one line per finding,
`<key>: <what is wrong>`:
  - no `**Rule:**` line, or an empty one;
  - no `**Applies when:**` line, or an empty one;
  - the `**Because:**` line cites no `[[key]]`.
Exit 0 when nothing is found, 1 when there are findings, 2 on `NOT DONE — <reason>` (the box cannot be read).
The verb writes nothing.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
RULE = re.compile(r"^\*\*Rule:\*\*[ \t]*\S", re.MULTILINE)
APPLIES = re.compile(r"^\*\*Applies when:\*\*[ \t]*\S", re.MULTILINE)
BECAUSE = re.compile(r"^\*\*Because:\*\*(.*)$", re.MULTILINE)
LINK = re.compile(r"\[\[[^\]]+\]\]")


def findings_of(entry, body):
    """The findings for one `lesson` entry whose file text is `body`."""
    out = []
    key = entry["key"]
    if not RULE.search(body):
        out.append(f"{key}: has no `**Rule:**` line")
    if not APPLIES.search(body):
        out.append(f"{key}: has no `**Applies when:**` line")
    because = BECAUSE.search(body)
    if not because or not LINK.search(because.group(1)):
        out.append(f"{key}: `**Because:**` cites no [[key]] of the entry that taught the rule")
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
        if entry.get("kind") != "lesson":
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
