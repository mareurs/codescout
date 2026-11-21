"""Check the frictions collection: an FR-N held twice, an fr that disagrees with its heading, a verified status with no FR-N.

`codescout box frictions check` reports the findings of the collection, then runs this script. It
prints one line per finding and exits 1 when there is one, 0 when there is none (it prints nothing
then). Read-only: it writes nothing.

Findings:
  - one `FR-N` held by two entries, in the `fr` field or the first `## FR-N — ` heading;
  - an entry whose `fr` field and first-heading token differ;
  - an entry with status `open`, `fixing` or `fixed-verified` and no `FR-N` in either place.
An `inbox`, `wontfix`, `not-a-friction` or `duplicate` entry may have no `FR-N`.
"""
import importlib.util
import os
import sys
from pathlib import Path

import codescout

# `python -P` keeps the script's folder off sys.path, so the shared code loads by path.
_spec = importlib.util.spec_from_file_location(
    "frictions_promote", Path(__file__).resolve().with_name("promote.py")
)
promote = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(promote)

REFUSAL = promote.REFUSAL
NEEDS_FR = {"open", "fixing", "fixed-verified"}


def field_of(doc):
    fr = (doc.get("extra") or {}).get("fr")
    return fr if isinstance(fr, str) and promote.FR_TOKEN.fullmatch(fr) else None


def heading_of(doc):
    match = promote.FR_HEADING.search(doc.get("body") or "")
    return match.group(1) if match else None


def findings(docs):
    found = []
    holders = {}
    for doc in docs:
        key = promote.key_of(doc)
        field, heading = field_of(doc), heading_of(doc)
        for token in {field, heading} - {None}:
            holders.setdefault(token, []).append(key)
        if field and heading and field != heading:
            found.append(f"{key}: the fr field says {field} but the heading says {heading}")
        if not field and not heading and doc.get("status") in NEEDS_FR:
            found.append(f"{key} is {doc.get('status')} and has no FR-N")
    for token, keys in sorted(holders.items(), key=lambda kv: int(kv[0][3:])):
        if len(keys) > 1:
            found.append(f"{token} is held by {' and '.join(sorted(keys))}")
    return found


def main(argv=None):
    root = os.environ.get("CODESCOUT_PROJECT", "")
    try:
        docs = [codescout.doc.get(id=r["id"], full=True) for r in promote.entry_rows(root)]
        found = findings(docs)
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    for line in found:
        print(line)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
