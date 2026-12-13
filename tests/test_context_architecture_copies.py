"""The scripts of the `context-engineering/architecture` collection are copies of the repo-local template's scripts.

`codescout box new` copies the template's `scripts/` folder once. A later change to the template does not reach the
collection by itself, so this test fails when the two folders differ in any file, in either direction.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEMPLATE = ROOT / ".codescout" / "box" / "templates" / "context-architecture" / "scripts"
COLLECTION = ROOT / "docs" / "boxes" / "context-engineering" / "architecture" / "scripts"


def files_of(folder):
    return {p.relative_to(folder) for p in folder.rglob("*") if p.is_file() and "__pycache__" not in p.parts}


def test_the_collection_scripts_match_the_template():
    assert COLLECTION.is_dir(), f"{COLLECTION} does not exist: make the collection with `codescout box new`"
    template, collection = files_of(TEMPLATE), files_of(COLLECTION)
    assert template == collection, f"only in the template: {sorted(template - collection)}; only in the collection: {sorted(collection - template)}"
    differing = [str(p) for p in sorted(template) if (TEMPLATE / p).read_bytes() != (COLLECTION / p).read_bytes()]
    assert not differing, f"these files differ between the template and the collection: {differing}"
