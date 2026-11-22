"""Repair what has one correct reading in the decisions box, and print what a person must do.

`codescout box adr heal` runs the findings of `check.py` and acts on two of them. `--dry-run` prints
`would heal ...` and writes nothing.

Repaired (one line, `healed <entry>: Superseded by [[<successor>]]`):
  - F7  a `superseded` entry with no `**Superseded by:**` line when exactly one entry's
        `**Supersedes:**` line names it: heal appends `**Superseded by:** [[<successor>]]` to its body.

Printed, never written (`not healed <entry>: ...`):
  - F6  a whole-file anchor whose file moved to exactly one other tracked path: heal prints the
        `codescout box adr reaffirm <entry> --anchor ...` command with the moved anchor replaced.
        The door cannot rewrite the `anchors` list, and a reaffirm is a judgment that the decision
        still holds at the new path, so a person runs the command after reading the decision.

Heal never closes, reaffirms or supersedes an entry and never rewrites the text of a decision. It
prints `nothing to heal` when there is nothing to do. Exit 0; 2 with `NOT DONE — <reason>` when the
git index or codescout cannot be read, or the door refuses a write.
"""
import importlib.util
import os
import re
import sys
from pathlib import Path

import codescout

# `python -P` keeps the script's folder off sys.path, so the shared code loads by path.
_spec = importlib.util.spec_from_file_location("adr_check", Path(__file__).resolve().with_name("check.py"))
check = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(check)

MOVED = re.compile(r"^the anchor (.+) is not tracked; moved to (.+): re-set the anchor")


def _reaffirm_line(doc, old, new):
    targets = []
    for target, _digest in check._anchors(doc):
        targets.append(new if target == old else target)
    flags = " ".join(f"--anchor {t}" for t in targets)
    key = check.key_of(doc)
    return (
        f"not healed {key}: anchor {old} moved to {new}; the door cannot rewrite anchors. "
        f"After you judge the decision, run: codescout box adr reaffirm {key} {flags}"
    )


def plan(docs, found):
    """The actions for `found`: ('heal', doc, successor) and ('print', line)."""
    by_key = {check.key_of(d): d for d in docs}
    actions = []
    for f in found:
        if f.code == "F7" and f.repair and f.entry in by_key:
            actions.append(("heal", by_key[f.entry], f.repair["successor"]))
        elif f.code == "F6" and f.entry in by_key:
            match = MOVED.match(f.text)
            if match:
                actions.append(("print", _reaffirm_line(by_key[f.entry], match.group(1), match.group(2))))
    return actions


def main(argv=None, read=None):
    args = sys.argv[1:] if argv is None else argv
    if args not in ([], ["--dry-run"]):
        print(f"{check.REFUSAL}usage: heal [--dry-run]")
        return 2
    dry = bool(args)
    root = os.environ.get("CODESCOUT_PROJECT") or os.getcwd()
    try:
        docs = check.entries(root)
        found = check.findings(root, docs, check.tracked_paths(root), read or check._read_text)
        actions = plan(docs, found)
        for action in actions:
            if action[0] == "print":
                print(action[1])
                continue
            _, doc, successor = action
            if dry:
                print(f"would heal {check.key_of(doc)}: Superseded by [[{successor}]]")
                continue
            body = doc.get("body") or ""
            codescout.doc.update(
                id=doc["id"], patch={"body": f"{body}\n**Superseded by:** [[{successor}]]\n"}
            )
            print(f"healed {check.key_of(doc)}: Superseded by [[{successor}]]")
    except check.Refusal as e:
        print(f"{check.REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{check.REFUSAL}codescout failed: {e}")
        return 2
    if not actions:
        print("nothing to heal")
    return 0


if __name__ == "__main__":
    sys.exit(main())
