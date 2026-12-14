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
`feature` is the index into `features`; its key is read from the box by the title, so file the
features first. A title that a live entry holds is answered with "do not file it again": that call
counts as done, so a run that stopped halfway can run again. `--dry-run` prints the calls only.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

BOX = "context-engineering/composition"
BOX_DIR = Path("docs/boxes") / BOX


class TableError(Exception):
    pass


def load_table(path):
    """The table at `path`, or a TableError that names the first thing wrong with it."""
    table = json.loads(Path(path).read_text(encoding="utf-8"))
    for key in ("surface", "source", "features", "fragments"):
        if key not in table:
            raise TableError(f"the table has no `{key}`")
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
        if not isinstance(frag["feature"], int) or not 0 <= frag["feature"] < len(titles):
            raise TableError(f"fragment {frag['name']}: `feature` is not an index of `features`")
    return table


def feature_key(title, box_dir=BOX_DIR):
    """The entry key of the feature entry titled `title`: the stem of the file that holds that title."""
    pattern = re.compile(r"^title: " + re.escape(title) + r"$", re.M)
    for path in sorted(box_dir.glob("*.md")):
        if pattern.search(path.read_text(encoding="utf-8")):
            return path.stem
    raise TableError(f"no feature entry titled {title!r}: file the features first")


def fragment_body(frag, table, box_dir=BOX_DIR):
    key = feature_key(table["features"][frag["feature"]]["title"], box_dir)
    return (f"**Holds:** {frag['holds']}\n\n**Part of:** [[{table['surface']}]]\n\n"
            f"**Provides:** [[{key}]]\n")


def run(args, stdin, dry):
    print("codescout box", BOX, *args)
    if dry:
        return
    r = subprocess.run(["codescout", "box", BOX, *args], input=stdin, capture_output=True, text=True)
    print((r.stdout + r.stderr).strip()[-300:])
    if r.returncode == 2 and "do not file it again" in r.stdout + r.stderr:
        return
    if r.returncode:
        sys.exit(f"FAILED: {args}")


def main(argv):
    dry = "--dry-run" in argv
    argv = [a for a in argv if a != "--dry-run"]
    if len(argv) != 2 or argv[1] not in ("features", "fragments"):
        sys.exit(__doc__)
    try:
        table = load_table(argv[0])
        if argv[1] == "features":
            for f in table["features"]:
                run(["add", "--kind", "feature", "--title", f["title"], "--text", "body", "-"], f["body"], dry)
        else:
            for frag in table["fragments"]:
                body = fragment_body(frag, table)
                run(["add", "--kind", "fragment", "--title", f"{frag['name']}: {frag['summary']}",
                     "--anchor", f"{table['source']}#@{frag['name']}", "--text", "body", "-"], body, dry)
    except (TableError, OSError, json.JSONDecodeError) as e:
        sys.exit(f"refused: {e}")


if __name__ == "__main__":
    main(sys.argv[1:])
