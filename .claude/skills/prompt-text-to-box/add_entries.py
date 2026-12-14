#!/usr/bin/env python3
"""File the features and the fragments of one prompt file in context-engineering/composition.

usage: add_entries.py TABLE.json features|fragments [--dry-run]

TABLE.json:
  {"surface": "<entry key of the context-map surface>",
   "source": "src/prompts/<file>.md",
   "features": [{"title": "the prompt ...", "body": "The prompt says ..."}],
   "fragments": [{"name": "<segment>", "summary": "...", "holds": "...", "feature": 0}]}

`features` files each feature entry. `fragments` files one fragment per segment, anchored at
`<source>#@<name>`, with `**Holds:**`, `**Part of:** [[surface]]` and `**Provides:** [[feature key]]`.
`feature` is the index into `features`, or a list of indexes when the segment gives several features
(the links are written side by side on the `**Provides:**` line). The key of a feature is read from the box: the one live
`feature` entry with that title (none or two: refused), so file the features first.

A run that stopped halfway can run again. A feature whose title a live entry holds is skipped. A
fragment is skipped when a live fragment titled `<name>: …` exists, whatever its summary. `--dry-run`
prints the calls only. Run from the repository root: `source` is read there. A segment of `source`
that the table does not name is listed as a note; a fragment that names a segment `source` lacks is
refused.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

BOX = "context-engineering/composition"
SEG = re.compile(r"^<!-- @seg (\S+) -->\s*$", re.M)


class TableError(Exception):
    pass


def load_table(path):
    """The table at `path`, or a TableError that names the first thing wrong with it."""
    table = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(table, dict):
        raise TableError("the table is not a JSON object")
    for key in ("surface", "source", "features", "fragments"):
        if key not in table:
            raise TableError(f"the table has no `{key}`")
    for key in ("features", "fragments"):
        items = table[key]
        if not isinstance(items, list) or not all(isinstance(i, dict) for i in items):
            raise TableError(f"`{key}` is not a list of objects")
    for n, f in enumerate(table["features"]):
        if not f.get("title") or not f.get("body"):
            raise TableError(f"feature {n} needs a title and a body")
    titles = [f["title"] for f in table["features"]]
    if len(set(titles)) != len(titles):
        raise TableError("two features hold one title")
    names = set()
    for frag in table["fragments"]:
        for key in ("name", "summary", "holds", "feature"):
            if key not in frag:
                raise TableError(f"fragment {frag.get('name', '?')} has no `{key}`")
        if frag["name"] in names:
            raise TableError(f"fragment {frag['name']} is listed twice")
        names.add(frag["name"])
        for index in feature_indexes(frag):
            if isinstance(index, bool) or not isinstance(index, int) or not 0 <= index < len(titles):
                raise TableError(f"fragment {frag['name']}: `feature` is not an index of `features`")
    return table


def feature_indexes(frag):
    """The feature indexes of a fragment: its `feature`, one index or a non-empty list of them."""
    value = frag["feature"]
    if isinstance(value, list):
        if not value or len(set(map(repr, value))) != len(value):
            raise TableError(f"fragment {frag['name']}: `feature` is an empty list or repeats an index")
        return value
    return [value]


def segments_of(source, root=Path(".")):
    """The segment names of the file `source`, in order: its `<!-- @seg NAME -->` lines."""
    path = root / source
    if not path.is_file():
        raise TableError(f"`source` {source} is not a file under {root.resolve()}")
    return SEG.findall(path.read_text(encoding="utf-8"))


def check_coverage(table, root=Path(".")):
    """Refuse a fragment whose segment `source` lacks; return the segments that have no fragment."""
    have = set(segments_of(table["source"], root))
    named = {f["name"] for f in table["fragments"]}
    unknown = sorted(named - have)
    if unknown:
        raise TableError(f"no segment of {table['source']} is named: {', '.join(unknown)}")
    return sorted(have - named)


def live(entries, kind):
    return [e for e in entries if e.get("kind") == kind and e.get("status") == "current"
            and not e.get("archived")]


def feature_key(title, entries):
    """The key of the one live feature entry titled `title`."""
    found = [e["key"] for e in live(entries, "feature") if e.get("title") == title]
    if not found:
        raise TableError(f"no live feature entry titled {title!r}: file the features first")
    if len(found) > 1:
        raise TableError(f"{len(found)} live feature entries are titled {title!r}: {', '.join(found)}")
    return found[0]


def fragment_key(name, entries):
    """The key of a live fragment titled `<name>: …`, or None."""
    for e in live(entries, "fragment"):
        if e.get("title", "").startswith(f"{name}: "):
            return e["key"]
    return None


def fragment_body(frag, table, entries):
    keys = [feature_key(table["features"][i]["title"], entries) for i in feature_indexes(frag)]
    provides = " ".join(f"[[{k}]]" for k in keys)
    return (f"**Holds:** {frag['holds']}\n\n**Part of:** [[{table['surface']}]]\n\n"
            f"**Provides:** {provides}\n")


def box_entries():
    r = subprocess.run(["codescout", "box", BOX, "list", "--json"], capture_output=True, text=True)
    try:
        return json.loads(r.stdout)["entries"]
    except (ValueError, KeyError):
        raise TableError(f"`codescout box {BOX} list --json` gave no entries list: {r.stderr.strip()[-200:]}")


def run(args, stdin, dry):
    print("codescout box", BOX, *args)
    if dry:
        return
    r = subprocess.run(["codescout", "box", BOX, *args], input=stdin, capture_output=True, text=True)
    print((r.stdout + r.stderr).strip()[-300:])
    if r.returncode:
        sys.exit(f"FAILED: {args}")


def main(argv):
    dry = "--dry-run" in argv
    argv = [a for a in argv if a != "--dry-run"]
    if len(argv) != 2 or argv[1] not in ("features", "fragments"):
        sys.exit(__doc__)
    try:
        table = load_table(argv[0])
        uncovered = check_coverage(table)
        if uncovered:
            print(f"note: {len(uncovered)} segment(s) of {table['source']} have no fragment in the "
                  f"table: {', '.join(uncovered)}")
        entries = box_entries()
        if argv[1] == "features":
            for f in table["features"]:
                if any(e.get("title") == f["title"] for e in live(entries, "feature")):
                    print(f"skip: a live feature is titled {f['title']!r}")
                    continue
                run(["add", "--kind", "feature", "--title", f["title"], "--text", "body", "-"], f["body"], dry)
        else:
            for frag in table["fragments"]:
                have = fragment_key(frag["name"], entries)
                if have:
                    print(f"skip: {frag['name']} is filed as {have}")
                    continue
                body = fragment_body(frag, table, entries)
                run(["add", "--kind", "fragment", "--title", f"{frag['name']}: {frag['summary']}",
                     "--anchor", f"{table['source']}#@{frag['name']}", "--text", "body", "-"], body, dry)
    except (TableError, OSError, json.JSONDecodeError) as e:
        sys.exit(f"refused: {e}")


if __name__ == "__main__":
    main(sys.argv[1:])
