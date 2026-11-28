"""Turn two or more open frictions of one pattern into one `hookify` entry.

    codescout box <address> hookify <friction-key> <friction-key>... --title T --predicate P \\
        --decision deny|warn --reason R [--promote-when W]

Each key is an entry key or a fragment of one. The verb files the `hookify` entry as `proposed`, cites
the frictions in its `**Confirming data:**` line and in the field `related`, and closes each friction
as `promoted`. Every write goes through `codescout.box`, the one write door.

Output, one item per line: the key of the new entry, then `promoted: <key>, <key>...`.

A refusal prints `NOT DONE — <reason>` and exits 2, and writes nothing:
  - fewer than two keys, or `--title`, `--predicate`, `--decision` or `--reason` is missing;
  - `--decision` is neither `deny` nor `warn`;
  - a key names no entry, names more than one, or names an entry that is not an open `friction`;
  - the same entry is named twice.
If the `hookify` entry is filed and a friction then fails to close, the verb prints `NOT FINISHED — ...`
and exits 1: close the friction by hand with `codescout box <address> close <key> promoted`.
"""
import argparse
import os
import sys

import codescout

REFUSAL = "NOT DONE — "
UNFINISHED = "NOT FINISHED — "
MIN_FRICTIONS = 2
DECISIONS = ("deny", "warn")


def resolve(entries, fragment):
    """The one entry whose key is `fragment`, or whose key holds it; raise ValueError when none or many."""
    exact = [e for e in entries if e.get("key") == fragment]
    found = exact or [e for e in entries if fragment in str(e.get("key", ""))]
    if not found:
        raise ValueError(f"`{fragment}` names no entry of this box")
    if len(found) > 1:
        keys = ", ".join(str(e.get("key")) for e in found)
        raise ValueError(f"`{fragment}` names {len(found)} entries ({keys}); give more of the key")
    return found[0]


def pick_frictions(entries, fragments):
    """The open frictions that `fragments` name, in order; raise ValueError on the first fault."""
    if len(fragments) < MIN_FRICTIONS:
        raise ValueError(
            f"a pattern needs {MIN_FRICTIONS} frictions or more, and {len(fragments)} was given; "
            "one slip is not a pattern"
        )
    picked = []
    for fragment in fragments:
        entry = resolve(entries, fragment)
        if entry.get("kind") != "friction":
            raise ValueError(f"`{entry['key']}` is a `{entry.get('kind')}`, not a friction")
        if entry.get("status") != "open":
            raise ValueError(f"`{entry['key']}` is `{entry.get('status')}`, not `open`")
        if any(entry["key"] == p["key"] for p in picked):
            raise ValueError(f"`{entry['key']}` is named twice")
        picked.append(entry)
    return picked


def body_of(keys, predicate, decision, reason, promote_when):
    """The body of the `hookify` entry, in the shape the readme shows."""
    cited = ", ".join(f"[[{k}]]" for k in keys)
    lines = [
        f"**Pattern:** {predicate}",
        "",
        f"**Confirming data:** {cited}",
        "",
        f"**Predicate:** {predicate}",
        "",
        f"**Decision:** {decision}",
        "",
        f"**Reason text:** {reason}",
        "",
        f"**Promote when:** {promote_when}",
    ]
    return "\n".join(lines)


def parser():
    p = argparse.ArgumentParser(prog="hookify", add_help=False)
    p.add_argument("keys", nargs="*")
    p.add_argument("--title")
    p.add_argument("--predicate")
    p.add_argument("--decision")
    p.add_argument("--reason")
    p.add_argument("--promote-when", default="two more confirmed frictions of this pattern")
    return p


def main(argv=None):
    args, unknown = parser().parse_known_args(sys.argv[1:] if argv is None else argv)
    if unknown:
        print(f"{REFUSAL}hookify does not take `{unknown[0]}`; usage: hookify <key> <key>... --title T --predicate P --decision deny|warn --reason R")
        return 2
    missing = [n for n in ("title", "predicate", "decision", "reason") if not getattr(args, n)]
    if missing:
        print(f"{REFUSAL}missing {', '.join('--' + n for n in missing)}")
        return 2
    if args.decision not in DECISIONS:
        print(f"{REFUSAL}--decision is `{args.decision}`; it must be `deny` or `warn`")
        return 2
    box = codescout.box.key()
    where = ["--project", os.environ["CODESCOUT_PROJECT"]] if os.environ.get("CODESCOUT_PROJECT") else []
    try:
        answer = codescout.run("box", *where, box, "list", "--json")
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        print(f"{REFUSAL}`codescout box {box} list --json` returned no `entries` list")
        return 2
    try:
        frictions = pick_frictions(entries, args.keys)
    except ValueError as e:
        print(f"{REFUSAL}{e}")
        return 2
    keys = [f["key"] for f in frictions]
    try:
        new_key = codescout.box.add(
            kind="hookify",
            status="proposed",
            title=args.title,
            body=body_of(keys, args.predicate, args.decision, args.reason, args.promote_when),
            fields={"related": keys},
        )
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}{e}")
        return 2
    print(new_key)
    done, failed = [], []
    for key in keys:
        try:
            codescout.box.close(key, "promoted", f"**Promoted to:** [[{new_key}]]")
            done.append(key)
        except codescout.CodescoutError as e:
            failed.append((key, e))
    if done:
        print("promoted: " + ", ".join(done))
    for key, e in failed:
        print(f"{UNFINISHED}`{key}` stays open ({e}); run: codescout box {box} close {key} promoted")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
