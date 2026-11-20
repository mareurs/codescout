"""File one entry in the residuals stream, checked for a live entry with the same title.

Input on stdin is one JSON object:
    {"entry_kind": "residual", "title": "...", "body": "...", "status": "open",
     "fields": {"direction": "box", "source": "docs/issues/..."}}
`status` and `fields` are optional. The status goes through unchanged: this verb never picks one.

Output: the new entry's key on one line.

A refusal prints `NOT DONE — <reason>` and exits 2:
  - the input is not what the contract says;
  - a live entry of this stream has the same title (case, spacing and punctuation aside).
The entry is created through `codescout.doc.create`, the one write door; this verb opens no file.
"""
import json
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
NOT_ENTRIES = {"readme.md", "index.md", "statistics.md"}


class Refusal(Exception):
    """The verb refuses to file; the message is the reason."""


def read_input():
    try:
        data = json.loads(sys.stdin.read())
    except (ValueError, OSError):
        raise Refusal("the input on stdin is not JSON; send one JSON object")
    if not isinstance(data, dict):
        raise Refusal("the input must be one JSON object")
    for name in ("entry_kind", "title", "body"):
        value = data.get(name)
        if not isinstance(value, str) or not value.strip():
            raise Refusal(f"`{name}` is missing or empty; it must be a non-empty string")
    fields = data.get("fields", {})
    if not isinstance(fields, dict):
        raise Refusal("`fields` must be a JSON object such as {\"direction\": \"box\"}")
    status = data.get("status")
    if status is not None and not isinstance(status, str):
        raise Refusal("`status` must be a string when given")
    return data


def normalise(title):
    """Lowercase, punctuation removed, whitespace collapsed."""
    return " ".join(re.sub(r"[^\w\s]", "", title.lower()).split())


def path_of(row):
    """Where the row lives: its `rel_path`, else the older `abs_path`; empty when it names neither."""
    return str(row.get("rel_path") or row.get("abs_path") or "")


def live_titles():
    """Titles of the live entries of this stream: `find` hides archived rows by default."""
    prefix = codescout.box.dir().rstrip("/") + "/"
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": prefix}})
    return [
        (str(r.get("title", "")), r)
        for r in rows
        if os.path.basename(path_of(r)) not in NOT_ENTRIES
    ]


def add_entry():
    data = read_input()
    title = data["title"].strip()
    wanted = normalise(title)
    for existing, row in live_titles():
        if normalise(existing) == wanted:
            where = path_of(row) or row.get("id", "?")
            raise Refusal(
                f"a live entry already has this title: {where}; "
                "do not file it again, update that entry instead"
            )
    args = {
        "collection": codescout.box.key(),
        "kind": data["entry_kind"],
        "title": title,
        "extra": data.get("fields", {}),
        "body": data["body"],
    }
    if data.get("status") is not None:
        args["status"] = data["status"]
    result = codescout.doc.create(**args)
    key = result.get("key") if isinstance(result, dict) else None
    if not key:
        raise Refusal(f"the entry was created but the answer names no key: {result!r}")
    print(key)


def main():
    try:
        add_entry()
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
