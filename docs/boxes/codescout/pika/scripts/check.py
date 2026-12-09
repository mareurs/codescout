"""Report the `hookify` entries of this box that break the rules of its readme.

    codescout box <address> check

Runs after the core check. Reads every `hookify` entry and prints one line per finding,
`<key>: <what is wrong>`. An entry that is `landed`, `deferred` or `dropped` is settled, so it is
not checked: a rule moved in from an old tracker has no `**Confirming data:**` line to show.
  - the entry cites fewer than two frictions in its `**Confirming data:**` line (`[[key]]` links);
  - the entry is `drafted` or `active` and has no `**Rule file:**` line.
Exit 0 when nothing is found, 1 when there are findings, 2 on `NOT DONE — <reason>` (the box cannot be read).
The verb writes nothing.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
MIN_CITED = 2
SETTLED = ("landed", "deferred", "dropped")
NEEDS_RULE_FILE = ("drafted", "active")
CONFIRMING = re.compile(r"^\*\*Confirming data:\*\*(.*)$", re.MULTILINE)
RULE_FILE = re.compile(r"^\*\*Rule file:\*\*\s*\S", re.MULTILINE)
LINK = re.compile(r"\[\[([^\]]+)\]\]")


def findings_of(entry, body):
    """The findings for one `hookify` entry whose file text is `body`."""
    out = []
    if entry.get("status") in SETTLED:
        return out
    line = CONFIRMING.search(body)
    cited = LINK.findall(line.group(1)) if line else []
    if len(set(cited)) < MIN_CITED:
        out.append(f"{entry['key']}: cites {len(set(cited))} frictions in `**Confirming data:**`; a rule needs {MIN_CITED} or more")
    if entry.get("status") in NEEDS_RULE_FILE and not RULE_FILE.search(body):
        out.append(f"{entry['key']}: is `{entry['status']}` and has no `**Rule file:**` line")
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
    found = []
    for entry in entries:
        if entry.get("kind") != "hookify":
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
