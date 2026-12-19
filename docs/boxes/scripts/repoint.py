"""Repoint the citations of documents that moved, in any box: `codescout box repoint '<json>'`.

A move re-keys a document: its path, its key (the file name without `.md`) and its id change, and
every citation of the old name resolves to nothing. This verb rewrites those citations in the
bodies of the live documents of the catalog, through the door `codescout.doc.update`.

Input is one JSON object, as the first argument or on stdin:
    {"moves": {"docs/issues/old-name.md": "docs/boxes/quality/bugs/new-name.md"},
     "ids": {"<old id>": "<new id>"}, "apply": false, "skip": ["docs/plans/busy.md"]}
`moves` is required: each old path maps to its new path. The old and the new key come from the file
names. `ids` is optional. `apply` is optional and false by default: a dry run lists what would
change and writes nothing. `skip` is optional: documents whose path ends with one of its entries
are left alone and reported (a verb cannot run `git`, so a caller that must not touch a document
with uncommitted edits lists those documents here). `--text moves <file>` reads the moves from a
JSON file.

What it rewrites, in one pass (so `a -> b` and `b -> c` do not chain): the old path, the old key
when nothing joins it to a longer name (`[[old-key]]`, a bare key), and each old id. It never
touches frontmatter: a document that names an old path or key there is reported, as is a document
that still names an old key after the rewrite (a relative link such as `../issues/old-name.md`
needs a path that only the author can choose). Archived documents are not read.

Output: one line per document, then a summary. A refusal prints `NOT DONE — <reason>`, exit 2.

Duration: a dry run reads every live document (7 s in this repository), and `apply` also writes each
one through the door, so a repository with many documents can take longer than the 30 s default of
`run_command`: pass `timeout_secs` of 300. A call that dies half way is safe to run again, because
a rewritten citation no longer matches: the rerun rewrites only what is left. `apply` prints
`writing N document(s)` before the first write, then one `rewrote` line per document as it is written.

Maintain it as any verb (see `.codescout/harness.md`, "Add a verb"): its test is
`docs/boxes/scripts/tests/test_repoint.py`.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "


class Refusal(Exception):
    """The verb refuses to run; the message is the reason."""


def string_map(data, name, required):
    value = data.get(name)
    if value is None and not required:
        return {}
    if not isinstance(value, dict) or (required and not value):
        raise Refusal(f"`{name}` must be a JSON object that maps a name to a name" + (", and not empty" if required else ""))
    if not all(isinstance(k, str) and isinstance(v, str) and k and v for k, v in value.items()):
        raise Refusal(f"every key and value of `{name}` must be a non-empty string")
    return value


def read_input():
    try:
        data, rest = codescout.read_input()
    except codescout.InputError as e:
        raise Refusal(str(e))
    if rest:
        raise Refusal("unexpected argument(s): " + " ".join(rest))
    moves = string_map(data, "moves", True)
    ids = string_map(data, "ids", False)
    apply = data.get("apply", False)
    if not isinstance(apply, bool):
        raise Refusal("`apply` must be true or false")
    skip = data.get("skip", [])
    if not isinstance(skip, list) or not all(isinstance(s, str) and s for s in skip):
        raise Refusal("`skip` must be a list of non-empty path strings")
    return moves, ids, apply, skip


def stem(path):
    base = path.rstrip("/").rsplit("/", 1)[-1]
    return base[:-3] if base.endswith(".md") else base


def build(moves, ids):
    """The three maps of one pass: whole paths, keys, ids."""
    paths = dict(moves)
    keys = {stem(old): stem(new) for old, new in moves.items() if stem(old) != stem(new)}
    return paths, keys, dict(ids)


def alternatives(names):
    return "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))


def patterns(paths, keys, ids):
    """The rewrite pattern, and the pattern that finds a key the rewrite left behind."""
    parts = []
    if paths:
        parts.append(r"(?<![\w-])(?:%s)" % alternatives(paths))
    if keys:
        parts.append(r"(?<![\w/.-])(?:%s)" % alternatives(keys))
    if ids:
        parts.append(r"(?<![\w-])(?:%s)" % alternatives(ids))
    rewrite = re.compile("(?:" + "|".join(parts) + r")(?![\w-])")
    left = [*paths, *keys]
    leftover = re.compile("(?:" + alternatives(left) + r")(?![\w-])") if left else None
    return rewrite, leftover


def split(text):
    """The frontmatter and the body of a document; `None` for the frontmatter when there is none."""
    if text.startswith("---\n"):
        parts = text.split("---\n", 2)
        if len(parts) == 3:
            return parts[1], parts[2]
    return None, text


def git_root(start):
    """The nearest folder at or above `start` that holds `.git` (a folder, or the file of a linked
    worktree), as `lookup_git_root` finds it in the core; `start` itself when there is none."""
    start = os.path.realpath(start) if start else start
    cur = start
    while cur:
        if os.path.exists(os.path.join(cur, ".git")):
            return cur
        parent = os.path.dirname(cur)
        if parent == cur:
            break
        cur = parent
    return start


def run():
    moves, ids, apply, skip = read_input()
    paths, keys, idmap = build(moves, ids)
    table = {**paths, **keys, **idmap}
    rewrite, leftover = patterns(paths, keys, idmap)
    changed, flagged, unreadable, skipped, replaced = [], [], [], [], 0
    root = git_root(os.environ.get("CODESCOUT_PROJECT", ""))
    for row in codescout.doc.find_iter():
        abs_path = str(row.get("abs_path") or "")
        rel = row.get("rel_path")
        if not abs_path and isinstance(rel, str) and rel and not row.get("repo"):
            # The derived read of an opted-in checkout names a file by `rel_path` only, relative
            # to the git root (a project can be a subfolder of its repository).
            abs_path = os.path.join(root, rel) if root else rel
        if any(abs_path == s or abs_path.endswith("/" + s) for s in skip):
            skipped.append(abs_path)
            continue
        try:
            with open(abs_path, encoding="utf-8") as handle:
                text = handle.read()
        except (OSError, UnicodeDecodeError):
            unreadable.append(abs_path)
            continue
        front, body = split(text)
        if front is None:
            if rewrite.search(body) or (leftover and leftover.search(body)):
                flagged.append((abs_path, ["has no frontmatter: the door would add one, so it is not rewritten"]))
            continue
        notes = []
        if rewrite.search(front):
            notes.append("names an old path, key or id in its frontmatter (not rewritten)")
        new_body, count = rewrite.subn(lambda m: table[m.group(0)], body)
        if leftover and leftover.search(new_body):
            notes.append("still names an old key in a form that was not rewritten")
        if count:
            changed.append((row, abs_path, new_body, count))
            replaced += count
        if notes:
            flagged.append((abs_path, notes))
    if apply and changed:
        print(f"writing {len(changed)} document(s), {replaced} citation(s)")
    for row, abs_path, new_body, count in changed:
        if apply:
            codescout.doc.update(id=row.get("id") or row["key"], patch={"body": new_body})
        print(f"{'rewrote' if apply else 'would rewrite'} {os.path.basename(abs_path)}: {count} citation(s)  [{abs_path}]")
    for abs_path, notes in flagged:
        for note in notes:
            print(f"not rewritten: {os.path.basename(abs_path)} {note}  [{abs_path}]")
    for abs_path in unreadable:
        print(f"unreadable, skipped: {abs_path}")
    for abs_path in skipped:
        print(f"skipped (named in skip): {os.path.basename(abs_path)}  [{abs_path}]")
    if not changed and not flagged:
        print("nothing to repoint")
    else:
        print(f"{len(changed)} document(s), {replaced} citation(s); {len(flagged)} document(s) need a hand")
    if changed and not apply:
        print('dry run: pass {"apply": true} to write')


def main():
    try:
        run()
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
