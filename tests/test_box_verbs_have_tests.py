"""Every box verb has a test of its own, inside its box: `<key>/tests/test_<verb>.py`.

A verb is code that the repository owns and must keep working. A verb that nobody tests breaks
without notice when the readme of its box, the door `codescout.doc.*` or the helper changes. The
scanner is a function that the test also runs on planted folders, so a scanner that finds nothing
cannot pass.

This test enforces only that a test file exists. Keeping the verb alive stays with the person who
changes the box: when a readme changes its fields or statuses, run the box's verb tests, and
delete a verb that has no use left together with its test.

A verb of a box is `scripts/<key>/<verb>.py`; its test is `scripts/<key>/tests/test_<verb>.py`. A
root verb is `scripts/<verb>.py`; its test is `scripts/tests/test_<verb>.py`. A hyphen in a verb
becomes `_` in the test file name (`measure-usage.py` is `tests/test_measure_usage.py`). `check.py`
is a verb like the others.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def missing_tests(scripts):
    """The test paths, relative to `scripts`, that a verb of `scripts` needs and does not have."""
    scripts = Path(scripts)
    verbs = [v for v in scripts.glob("*/*.py") if v.parent.name != "tests"]
    verbs += list(scripts.glob("*.py"))
    missing = []
    for verb in sorted(verbs, key=lambda v: v.relative_to(scripts).as_posix()):
        wanted = verb.parent / "tests" / f"test_{verb.stem.replace('-', '_')}.py"
        if not wanted.is_file():
            missing.append(wanted.relative_to(scripts).as_posix())
    return missing


def test_every_verb_of_this_repository_has_its_test():
    scripts = ROOT / ".codescout" / "box" / "scripts"
    assert scripts.is_dir(), f"{scripts} is the folder of the verbs"
    assert list(scripts.glob("*/*.py")), "the scanner has verbs to look at"
    assert missing_tests(scripts) == []


def test_the_scanner_wants_the_test_inside_the_box(tmp_path):
    (tmp_path / "box-one").mkdir()
    (tmp_path / "box-one" / "do-it.py").write_text("")
    (tmp_path / "box-one" / "__pycache__").mkdir()
    assert missing_tests(tmp_path) == ["box-one/tests/test_do_it.py"]
    (tmp_path / "box-one" / "tests").mkdir()
    (tmp_path / "box-one" / "tests" / "test_do_it.py").write_text("")
    assert missing_tests(tmp_path) == []


def test_a_root_verb_wants_its_test_in_the_root_tests_folder(tmp_path):
    (tmp_path / "re-point.py").write_text("")
    assert missing_tests(tmp_path) == ["tests/test_re_point.py"]


def test_a_test_file_is_not_a_verb(tmp_path):
    (tmp_path / "k" / "tests").mkdir(parents=True)
    (tmp_path / "k" / "tests" / "test_x.py").write_text("")
    (tmp_path / "tests").mkdir(exist_ok=True)
    (tmp_path / "tests" / "test_y.py").write_text("")
    assert missing_tests(tmp_path) == []
