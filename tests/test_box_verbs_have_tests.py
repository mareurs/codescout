"""Every box verb has a test of its own, beside it: `<scripts>/tests/test_<verb>.py`.

A verb is code that the repository owns and must keep working. A verb that nobody tests breaks
without notice when the readme of its collection, the door `codescout.doc.*` or the helper
changes. The scanner is a function that the test also runs on planted folders, and the test of
this repository names verbs it must find, so a scanner that finds nothing cannot pass.

This test enforces only that a test file exists. Keeping the verb alive stays with the person who
changes the box: when a readme changes its fields or statuses, run the collection's verb tests,
and delete a verb that has no use left together with its test.

Verbs live in a `scripts/` folder of `docs/boxes/`: `<box>/<collection>/scripts/<verb>.py` for a
collection, `<box>/scripts/<verb>.py` for a box, `scripts/<verb>.py` for a root verb. The test of
a verb is `tests/test_<verb>.py` in the same `scripts/` folder. A hyphen in a verb becomes `_` in
the test file name (`measure-usage.py` is `tests/test_measure_usage.py`). `check.py` is a verb
like the others. A verb is a `.py` file directly in a `scripts/` folder, as the binary reads it;
a file in a folder below it is code the verbs read, not a verb.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Verbs of this repository the scanner must find, relative to `docs/boxes/`: a scan of the wrong
# folders misses them.
KNOWN_VERBS = [
    "knowledge/adr/scripts/check.py",
    "quality/bugs/scripts/import.py",
    "quality/frictions/scripts/note.py",
    "runtime/residuals/scripts/measure-usage.py",
    "scripts/repoint.py",
]


def scripts_folders(boxes):
    """The `scripts/` folders below `boxes` that hold verbs: the root's, a box's and a collection's."""
    boxes = Path(boxes)
    found = [boxes / "scripts", *boxes.glob("*/scripts"), *boxes.glob("*/*/scripts")]
    return sorted(f for f in found if f.is_dir())


def verbs(boxes):
    """The verbs below `boxes`, as paths relative to it: every `.py` file directly in a `scripts/` folder."""
    boxes = Path(boxes)
    return sorted(
        v.relative_to(boxes).as_posix()
        for folder in scripts_folders(boxes)
        for v in folder.glob("*.py")
        if v.is_file()
    )


def missing_tests(boxes):
    """The test paths, relative to `boxes`, that a verb below `boxes` needs and does not have."""
    boxes = Path(boxes)
    missing = []
    for rel in verbs(boxes):
        verb = boxes / rel
        wanted = verb.parent / "tests" / f"test_{verb.stem.replace('-', '_')}.py"
        if not wanted.is_file():
            missing.append(wanted.relative_to(boxes).as_posix())
    return missing


def test_every_verb_of_this_repository_has_its_test():
    boxes = ROOT / "docs" / "boxes"
    assert boxes.is_dir(), f"{boxes} is the folder of the boxes"
    found = verbs(boxes)
    for known in KNOWN_VERBS:
        assert known in found, f"the scanner finds the verb {known}: {found}"
    assert missing_tests(boxes) == []


def test_the_scanner_wants_the_test_inside_the_scripts_folder(tmp_path):
    scripts = tmp_path / "box-one" / "coll" / "scripts"
    scripts.mkdir(parents=True)
    (scripts / "do-it.py").write_text("")
    (scripts / "__pycache__").mkdir()
    assert missing_tests(tmp_path) == ["box-one/coll/scripts/tests/test_do_it.py"]
    (scripts / "tests").mkdir()
    (scripts / "tests" / "test_do_it.py").write_text("")
    assert missing_tests(tmp_path) == []


def test_a_test_of_another_scripts_folder_is_not_the_test_of_a_verb(tmp_path):
    scripts = tmp_path / "b" / "c" / "scripts"
    scripts.mkdir(parents=True)
    (scripts / "x.py").write_text("")
    (tmp_path / "b" / "scripts" / "tests").mkdir(parents=True)
    (tmp_path / "b" / "scripts" / "tests" / "test_x.py").write_text("")
    assert missing_tests(tmp_path) == ["b/c/scripts/tests/test_x.py"]


def test_a_box_verb_and_a_root_verb_want_their_tests_beside_them(tmp_path):
    (tmp_path / "scripts").mkdir()
    (tmp_path / "scripts" / "re-point.py").write_text("")
    (tmp_path / "b" / "scripts").mkdir(parents=True)
    (tmp_path / "b" / "scripts" / "tidy.py").write_text("")
    assert missing_tests(tmp_path) == ["b/scripts/tests/test_tidy.py", "scripts/tests/test_re_point.py"]


def test_a_test_file_and_a_file_below_a_scripts_folder_are_no_verbs(tmp_path):
    (tmp_path / "b" / "k" / "scripts" / "tests").mkdir(parents=True)
    (tmp_path / "b" / "k" / "scripts" / "tests" / "test_x.py").write_text("")
    (tmp_path / "b" / "k" / "scripts" / "lib").mkdir()
    (tmp_path / "b" / "k" / "scripts" / "lib" / "shared.py").write_text("")
    # A `.py` file in a collection folder, outside `scripts/`, is no verb either.
    (tmp_path / "b" / "k" / "loose.py").write_text("")
    assert missing_tests(tmp_path) == []
