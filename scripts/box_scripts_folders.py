"""Where the verbs of the boxes live: the `scripts/` folders below `docs/boxes/`.

One discovery for the Python lane (`scripts/python-tests.py`) and the two guards of the verbs
(`tests/test_box_verbs_have_tests.py`, `tests/test_box_verbs_write_only_through_the_door.py`).

A verb folder is `<boxes>/scripts/` (the root verbs), `<boxes>/<box>/scripts/` (a box's) or
`<boxes>/<box>/<path...>/scripts/` (a collection's, at any depth: a box holds groups of
collections). The walk mirrors `walk_collections` in `src/librarian/lifecycle/box_folder.rs`: it
enters every folder except a hidden one, `files` and `tests`, and does not enter a `scripts`
folder, so a `scripts/` below another `scripts/` or below `files/`, `tests/` or a hidden folder is
no verb folder. The box named `scripts` is the root verbs folder, not a box to walk.
"""
from pathlib import Path

SKIPPED = frozenset({"files", "tests"})
SCRIPTS = "scripts"


def _walk(folder, found):
    for child in sorted(folder.iterdir()):
        if not child.is_dir() or child.name.startswith(".") or child.name in SKIPPED:
            continue
        if child.name == SCRIPTS:
            found.append(child)
        else:
            _walk(child, found)


def scripts_folders(boxes):
    """The `scripts/` folders below `boxes` that hold verbs, sorted."""
    boxes = Path(boxes)
    found = []
    if (boxes / SCRIPTS).is_dir():
        found.append(boxes / SCRIPTS)
    if boxes.is_dir():
        for box in sorted(boxes.iterdir()):
            if box.is_dir() and not box.name.startswith(".") and box.name != SCRIPTS:
                _walk(box, found)
    return sorted(found)
