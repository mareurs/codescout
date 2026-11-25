"""Every box verb has a test of its own, inside its collection: `<box>/<collection>/tests/test_<verb>.py`.

A verb is code that the repository owns and must keep working. A verb that nobody tests breaks
without notice when the readme of its collection, the door `codescout.doc.*` or the helper
changes. The scanner is a function that the test also runs on planted folders, and the test of
this repository names verbs it must find, so a scanner that finds nothing cannot pass.

This test enforces only that a test file exists. Keeping the verb alive stays with the person who
changes the box: when a readme changes its fields or statuses, run the collection's verb tests,
and delete a verb that has no use left together with its test.

A verb of a collection is `scripts/<box>/<collection>/<verb>.py`; its test is
`scripts/<box>/<collection>/tests/test_<verb>.py`. A root verb is `scripts/<verb>.py`; its test is
`scripts/tests/test_<verb>.py`. A hyphen in a verb becomes `_` in the test file name
(`measure-usage.py` is `tests/test_measure_usage.py`). `check.py` is a verb like the others. Any
`.py` file below `scripts/` that is not in a `tests/` folder is a verb.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Collection verbs of this repository the scanner must find: a scan at the wrong depth misses them.
KNOWN_VERBS = [
    "knowledge/adr/check.py",
    "quality/bugs/import.py",
    "quality/frictions/note.py",
    "runtime/residuals/measure-usage.py",
]


def verbs(scripts):
    """The verbs below `scripts`, as paths relative to it: every `.py` file outside a `tests/` folder."""
    scripts = Path(scripts)
    return sorted(
        v.relative_to(scripts).as_posix()
        for v in scripts.rglob("*.py")
        if "tests" not in v.relative_to(scripts).parts[:-1]
    )


def missing_tests(scripts):
    """The test paths, relative to `scripts`, that a verb of `scripts` needs and does not have."""
    scripts = Path(scripts)
    missing = []
    for rel in verbs(scripts):
        verb = scripts / rel
        wanted = verb.parent / "tests" / f"test_{verb.stem.replace('-', '_')}.py"
        if not wanted.is_file():
            missing.append(wanted.relative_to(scripts).as_posix())
    return missing


def test_every_verb_of_this_repository_has_its_test():
    scripts = ROOT / ".codescout" / "box" / "scripts"
    assert scripts.is_dir(), f"{scripts} is the folder of the verbs"
    found = verbs(scripts)
    for known in KNOWN_VERBS:
        assert known in found, f"the scanner finds the collection verb {known}: {found}"
    assert missing_tests(scripts) == []


def test_the_scanner_wants_the_test_inside_the_collection(tmp_path):
    coll = tmp_path / "box-one" / "coll"
    coll.mkdir(parents=True)
    (coll / "do-it.py").write_text("")
    (coll / "__pycache__").mkdir()
    assert missing_tests(tmp_path) == ["box-one/coll/tests/test_do_it.py"]
    (coll / "tests").mkdir()
    (coll / "tests" / "test_do_it.py").write_text("")
    assert missing_tests(tmp_path) == []


def test_a_test_beside_the_box_is_not_the_test_of_a_collection_verb(tmp_path):
    coll = tmp_path / "b" / "c"
    coll.mkdir(parents=True)
    (coll / "x.py").write_text("")
    (tmp_path / "b" / "tests").mkdir()
    (tmp_path / "b" / "tests" / "test_x.py").write_text("")
    assert missing_tests(tmp_path) == ["b/c/tests/test_x.py"]


def test_a_root_verb_wants_its_test_in_the_root_tests_folder(tmp_path):
    (tmp_path / "re-point.py").write_text("")
    assert missing_tests(tmp_path) == ["tests/test_re_point.py"]


def test_a_test_file_is_not_a_verb(tmp_path):
    (tmp_path / "b" / "k" / "tests").mkdir(parents=True)
    (tmp_path / "b" / "k" / "tests" / "test_x.py").write_text("")
    (tmp_path / "tests").mkdir(exist_ok=True)
    (tmp_path / "tests" / "test_y.py").write_text("")
    assert missing_tests(tmp_path) == []
