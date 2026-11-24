#!/usr/bin/env python3
"""Repoint the citations of moved files in the tracked plain files of a repository.

    python3 scripts/repoint_files.py moves.json [--root DIR] [--exclude GLOB]... [--apply]

The sibling of the box verb `.codescout/box/scripts/repoint.py`. The verb repoints the documents of
the catalog through the write door and cannot touch anything else; this script repoints every
other tracked text file: source comments, tests, scripts, memories and their anchors files. It
shares the verb's rules (`build` and `patterns`), so both rewrite in one pass, whole names only:
the old path, the old key (the file name without `.md`) and each old id.

`moves.json` is the verb's input: {"moves": {"old/path.md": "new/path.md"}, "ids": {"<old>": "<new>"}}.

What it adds to the verb's rules:
  - the file set is `git ls-files`: an untracked file is never touched;
  - a tracked file with uncommitted changes is skipped and reported, so a peer's edit is never
    swept into a commit of yours;
  - a relative link (`../issues/old-name.md`) is rewritten to the path from the linking file;
  - `.codescout/audit/` is append-only evidence and is never edited, and `--exclude GLOB` (matched
    against the path from the root; repeat it) keeps further paths out;
  - a file that is not UTF-8 text is left alone.

It writes only with `--apply`: a dry run lists what would change. A file that still names an old
key in a form it did not rewrite is reported for a hand edit. Run the tests of the changed files
before you commit them: a comment is safe, a string that a test reads is not.

Exit 0 when it ran, 2 with `NOT DONE — <reason>` when the input is not the contract.
"""
import argparse
import fnmatch
import importlib.util
import json
import os
import re
import subprocess
import sys
import types
from dataclasses import dataclass, field
from pathlib import Path

REFUSAL = "NOT DONE — "
VERB = Path(__file__).resolve().parent.parent / ".codescout" / "box" / "scripts" / "repoint.py"
NEVER_EDITED = (".codescout/audit/",)


class Refusal(Exception):
    """The input is not the contract; the message is the reason."""


@dataclass
class Change:
    path: str
    count: int


@dataclass
class Result:
    changed: list = field(default_factory=list)
    skipped: list = field(default_factory=list)
    left: list = field(default_factory=list)


def load_rules():
    """The verb's pure rules. The verb imports `codescout` at the top; a stub is enough for them."""
    saved = sys.modules.get("codescout")
    sys.modules["codescout"] = types.ModuleType("codescout")
    try:
        spec = importlib.util.spec_from_file_location("repoint_verb_rules", VERB)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    finally:
        if saved is None:
            sys.modules.pop("codescout", None)
        else:
            sys.modules["codescout"] = saved
    return module


def git(root, *args):
    done = subprocess.run(["git", *args], cwd=root, capture_output=True, check=True)
    return done.stdout.decode("utf-8", "surrogateescape")


def tracked(root):
    return sorted(p for p in git(root, "ls-files", "-z").split("\0") if p)


def dirty(root):
    """The paths with uncommitted changes, staged or not, and the untracked ones."""
    paths = set()
    entries = git(root, "status", "--porcelain", "-z").split("\0")
    skip_next = False
    for entry in entries:
        if skip_next:
            skip_next = False
            continue
        if len(entry) > 3:
            paths.add(entry[3:])
            if entry[0] in "RC":
                skip_next = True
    return paths


def relative_pattern(moves):
    """`../<dir>/<old-name>.md` links: the pattern, and the new path of each old tail."""
    tails = {}
    for old, new in moves.items():
        parts = old.rstrip("/").split("/")
        if len(parts) >= 2:
            tails[f"{parts[-2]}/{parts[-1]}"] = new
    if not tails:
        return None, tails
    alts = "|".join(re.escape(t) for t in sorted(tails, key=len, reverse=True))
    return re.compile(r"(?<![\w-])(?P<up>(?:\.\./)+)(?P<tail>%s)(?![\w-])" % alts), tails


def repoint(root, moves, ids, apply=False, exclude=()):
    """Rewrite the tracked text files under `root`; the `Result` says what changed, was skipped, was left."""
    root = Path(root)
    rules = load_rules()
    paths, keys, idmap = rules.build(moves, ids)
    table = {**paths, **keys, **idmap}
    rewrite, leftover = rules.patterns(paths, keys, idmap)
    relative, tails = relative_pattern(moves)
    busy = dirty(root)
    result = Result()
    for rel in tracked(root):
        if rel.startswith(NEVER_EDITED) or any(fnmatch.fnmatch(rel, g) for g in exclude):
            continue
        path = root / rel
        try:
            with open(path, encoding="utf-8", newline="") as handle:
                text = handle.read()
        except (OSError, UnicodeDecodeError):
            continue
        new, count = text, 0
        if relative:
            here = os.path.dirname(rel)

            def link(m):
                target = tails[m.group("tail")]
                return os.path.relpath(target, here or ".").replace(os.sep, "/")

            new, count = relative.subn(link, new)
        new, direct = rewrite.subn(lambda m: table[m.group(0)], new)
        count += direct
        if leftover and leftover.search(new):
            result.left.append(rel)
        if not count:
            continue
        if rel in busy:
            result.skipped.append(rel)
            continue
        result.changed.append(Change(rel, count))
        if apply:
            with open(path, "w", encoding="utf-8", newline="") as handle:
                handle.write(new)
    return result


def string_map(data, name, required):
    value = data.get(name)
    if value is None and not required:
        return {}
    if not isinstance(value, dict) or (required and not value):
        raise Refusal(f"`{name}` must be a JSON object that maps a name to a name" + (", and not empty" if required else ""))
    if not all(isinstance(k, str) and isinstance(v, str) and k and v for k, v in value.items()):
        raise Refusal(f"every key and value of `{name}` must be a non-empty string")
    return value


def read_spec(path):
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        raise Refusal(f"cannot read the moves file {path}: {e}")
    if not isinstance(data, dict):
        raise Refusal("the moves file must hold one JSON object")
    return string_map(data, "moves", True), string_map(data, "ids", False)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Repoint the citations of moved files in tracked text files.")
    parser.add_argument("spec", help="the JSON file with `moves` and optional `ids`")
    parser.add_argument("--root", default=".", help="the repository root (default: the current directory)")
    parser.add_argument("--exclude", action="append", default=[], metavar="GLOB", help="a path glob to leave alone; repeat it")
    parser.add_argument("--apply", action="store_true", help="write the changes; without it, a dry run")
    args = parser.parse_args(argv)
    try:
        moves, ids = read_spec(args.spec)
        result = repoint(args.root, moves, ids, apply=args.apply, exclude=args.exclude)
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except subprocess.CalledProcessError as e:
        print(f"{REFUSAL}git failed in {args.root}: {e.stderr.decode('utf-8', 'replace').strip()[:200]}")
        return 2
    verb = "rewrote" if args.apply else "would rewrite"
    for change in result.changed:
        print(f"{verb} {change.path}: {change.count} citation(s)")
    for rel in result.skipped:
        print(f"skipped (uncommitted changes): {rel}")
    for rel in result.left:
        print(f"not rewritten: {rel} still names an old key in a form that was not rewritten")
    if not (result.changed or result.skipped or result.left):
        print("nothing to repoint")
    else:
        total = sum(c.count for c in result.changed)
        print(f"{len(result.changed)} file(s), {total} citation(s); {len(result.skipped)} skipped, {len(result.left)} need a hand")
    if result.changed and not args.apply:
        print("dry run: pass --apply to write")
    return 0


if __name__ == "__main__":
    sys.exit(main())
