"""Repair what has one correct reading in the decisions box, and print what a person must do.

`codescout box adr heal` runs the findings of `check.py` and acts on two of them. `--dry-run` prints
`would heal ...` and writes nothing.

Repaired (one line, `healed <entry>: Superseded by [[<successor>]]`):
  - F7  a `superseded` entry with no `**Superseded by:**` line when exactly one entry's
        `**Supersedes:**` line names it: heal appends `**Superseded by:** [[<successor>]]` to its body.

Printed, never written (`not healed <entry>: ...`):
  - F6  a whole-file anchor whose file moved to exactly one other tracked path: heal prints the
        command with the moved anchors replaced, one command per entry. When an anchor of the entry
        cannot be resolved (no single moved path), heal prints `re-anchor <path> by hand` and no command.
        The door cannot rewrite the `anchors` list, and a reaffirm is a judgment that the decision
        still holds at the new path, so a person runs the command after reading the decision.

Heal never closes, reaffirms or supersedes an entry and never rewrites the text of a decision. It
prints `nothing to heal` when there is nothing to do. Exit 0; 2 with `NOT DONE — <reason>` when the
git index or codescout cannot be read, or the door refuses a write.

It takes what it acts on from `Finding.repair` (see `check.py`), never from the text of a finding: F7
`{"successor": <key>}`, F6 `{"from": <anchor target>, "to": <moved path or None>}`, where `None` is
the by-hand case.
"""
import importlib.util
import os
import shlex
import sys
from pathlib import Path

import codescout

# `python -P` keeps the script's folder off sys.path, so the shared code loads by path.
_spec = importlib.util.spec_from_file_location("adr_check", Path(__file__).resolve().with_name("check.py"))
check = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(check)


def _reaffirm_line(doc, moves, by_hand):
    """One line for an entry: the reaffirm command with every move replaced, or, when some anchor
    cannot be resolved, the by-hand text and no command (a command would name an untracked path)."""
    key = check.key_of(doc)
    moved = ", ".join(f"{old} moved to {new}" for old, new in moves.items())
    if by_hand:
        hand = ", ".join(f"re-anchor {t} by hand" for t in by_hand)
        return (
            f"not healed {key}: {hand}"
            + (f" ({moved})" if moved else "")
            + "; the door cannot rewrite anchors, so reaffirm only after every anchor is re-set"
        )
    targets = [moves.get(target, target) for target, _digest in check.anchors(doc)]
    flags = " ".join(f"--anchor {shlex.quote(t)}" for t in targets)
    collection = shlex.quote(codescout.box.key())
    return (
        f"not healed {key}: anchor {moved}; the door cannot rewrite anchors. "
        f"After you judge the decision, run: codescout box {collection} reaffirm {shlex.quote(key)} {flags}"
    )


def plan(docs, found):
    """The actions for `found`: ('heal', doc, successor) and ('print', line); one print per entry."""
    by_key = {check.key_of(d): d for d in docs}
    actions, anchors = [], {}
    for f in found:
        if f.code == "F7" and f.repair and f.entry in by_key:
            actions.append(("heal", by_key[f.entry], f.repair["successor"]))
        elif f.code == "F6" and f.entry in by_key:
            if f.entry not in anchors:
                anchors[f.entry] = ({}, [])
                actions.append(("anchors", f.entry))
            moves, by_hand = anchors[f.entry]
            if f.repair["to"]:
                moves[f.repair["from"]] = f.repair["to"]
            else:
                by_hand.append(f.repair["from"])
    return [
        ("print", _reaffirm_line(by_key[a[1]], *anchors[a[1]])) if a[0] == "anchors" else a
        for a in actions
    ]


def _whole(doc):
    """The entry as the door reads it, for a write: its `id` when its key names two documents, its body
    as `doc.update` takes it, and `overflow` when that body is cut."""
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": doc["rel_path"]}}, include_archived=True)
    row = next((r for r in rows if r["rel_path"] == doc["rel_path"]), {})
    ref = row.get("id") or check.key_of(doc)
    return ref, codescout.doc.get(id=ref, full=True)


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    if args not in ([], ["--dry-run"]):
        print(f"{check.REFUSAL}usage: heal [--dry-run]")
        return 2
    dry = bool(args)
    root = os.environ.get("CODESCOUT_PROJECT") or os.getcwd()
    try:
        docs = check.entries(root)
        found = check.findings(root, docs, check.tracked_paths(root), check.read_text)
        actions = plan(docs, found)
        for action in actions:
            if action[0] == "print":
                print(action[1])
                continue
            _, doc, successor = action
            ref, whole = _whole(doc)
            if whole.get("overflow"):
                # `doc.get` cut the body: writing it back would drop the rest of the entry.
                print(f"not healed {check.key_of(doc)}: its body is longer than one read returns")
                continue
            if dry:
                print(f"would heal {check.key_of(doc)}: Superseded by [[{successor}]]")
                continue
            body = whole.get("body") or ""
            codescout.doc.update(
                id=ref,
                patch={"body": f"{body}\n**Superseded by:** [[{successor}]]\n"},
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
