"""Move one legacy bug file of `docs/issues/` into the bugs box, as a new entry.

    codescout box bugs import docs/issues/2026-11-19-some-bug.md

The verb reads the legacy file and files one entry through `codescout.doc.create`, the one write
door. It keeps the title, the status, `severity`, `unverified`, `no_fix_commit`, `last_observed`,
`related` and the body. It drops the cluster tag, the owner, the `# BUG:` heading and the
`## Class fit` section, which the box does not use.

The verb never deletes the legacy file: a verb opens no file for writing. After a run, remove the
file with `git rm`, and the entry carries on in the box. The entry gets a new id and a key dated
today, so a citation of the old id or path stays with the old file.

Output: the new entry's key on one line.

A refusal prints `NOT DONE — <reason>` and exits 2:
  - the run does not name exactly one file, or the file cannot be read;
  - the file is not `kind: bug`;
  - a frontmatter line that the verb needs has a shape it cannot read (a folded or block scalar);
  - a live entry of this box has the same title (case, spacing and punctuation aside).

This verb is temporary: delete it, with `.codescout/box/scripts/quality/bugs/tests/test_import.py`, when `docs/issues/` holds
no bug that should move.
"""
import json
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
NOT_ENTRIES = {"readme.md", "index.md", "statistics.md"}
SCALARS = ("title", "status", "kind", "severity", "unverified", "no_fix_commit", "last_observed")
LISTS = ("related",)
CARRIED = ("severity", "unverified", "no_fix_commit", "last_observed")


class Refusal(Exception):
    """The verb refuses to file; the message is the reason."""


def scalar(key, raw):
    raw = raw.strip()
    if raw[:1] in (">", "|"):
        raise Refusal(f"`{key}` is a folded or block scalar; the verb reads one-line values only")
    if raw[:1] == "'":
        if len(raw) < 2 or not raw.endswith("'"):
            raise Refusal(f"`{key}` is a quoted value that does not end on its line")
        return raw[1:-1].replace("''", "'")
    if raw[:1] == '"':
        try:
            return json.loads(raw)
        except ValueError:
            raise Refusal(f"`{key}` is a double-quoted value that the verb cannot read")
    return raw


def parse(text):
    """The wanted frontmatter fields and the body of a legacy bug file."""
    parts = text.split("---\n", 2)
    if len(parts) != 3 or parts[0].strip():
        raise Refusal("the file has no frontmatter between two `---` lines")
    found, current = {}, None
    for line in parts[1].splitlines():
        top = re.match(r"^([A-Za-z_][\w-]*):(.*)$", line)
        if top:
            key, rest = top.group(1), top.group(2)
            current = None
            if key in LISTS and not rest.strip():
                found[key], current = [], key
            elif key in SCALARS:
                found[key] = scalar(key, rest)
        elif current and line.startswith("- "):
            found[current].append(scalar(current, line[2:]))
    return found, parts[2]


def clean_body(body):
    body = re.sub(r"(?ms)^## Class fit\n.*?(?=^## |\Z)", "", body)
    body = re.sub(r"(?m)^# BUG: .*\n+", "", body, count=1)
    return body.strip() + "\n"


def normalise(title):
    """Lowercase, punctuation removed, whitespace collapsed."""
    return " ".join(re.sub(r"[^\w\s]", "", title.lower()).split())


def path_of(row):
    """Where the row lives: its `rel_path`, else the older `abs_path`; empty when it names neither."""
    return str(row.get("rel_path") or row.get("abs_path") or "")


def live_titles():
    prefix = codescout.box.dir().rstrip("/") + "/"
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": prefix}})
    return [
        (str(r.get("title", "")), r)
        for r in rows
        if os.path.basename(path_of(r)) not in NOT_ENTRIES
    ]


def import_bug():
    paths = sys.argv[1:]
    if len(paths) != 1:
        raise Refusal(f"give exactly one legacy bug file: codescout box {codescout.box.key()} import <path>")
    try:
        with open(paths[0], encoding="utf-8") as handle:
            text = handle.read()
    except OSError as e:
        raise Refusal(f"cannot read {paths[0]}: {e.strerror or e}")
    fields, body = parse(text)
    if fields.get("kind") != "bug":
        raise Refusal(f"{paths[0]} is not `kind: bug`; only a bug file moves into this box")
    heading = re.search(r"(?m)^# (.+)$", body)
    title = fields.get("title", "").strip() or (heading.group(1).strip() if heading else "")
    title = re.sub(r"^BUG:\s*", "", title)
    if not title:
        raise Refusal("the file has no title")
    wanted = normalise(title)
    for existing, row in live_titles():
        if normalise(existing) == wanted:
            where = path_of(row) or row.get("id") or row.get("key") or "?"
            raise Refusal(
                f"a live entry already has this title: {where}; "
                "do not file it again, update that entry instead"
            )
    extra = {k: fields[k] for k in CARRIED if fields.get(k)}
    if fields.get("related"):
        extra["related"] = fields["related"]
    args = {
        "collection": codescout.box.key(),
        "kind": "bug",
        "title": title,
        "extra": extra,
        "body": clean_body(body),
    }
    if fields.get("status"):
        args["status"] = fields["status"]
    result = codescout.doc.create(**args)
    key = result.get("key") if isinstance(result, dict) else None
    if not key:
        raise Refusal(f"the entry was created but the answer names no key: {result!r}")
    print(key)


def main():
    try:
        import_bug()
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
