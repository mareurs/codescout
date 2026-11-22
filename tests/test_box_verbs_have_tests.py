"""Every box verb has a test of its own: `tests/test_box_<key>_<verb>.py`.

A verb is code that the repository owns and must keep working. A verb that nobody tests breaks
without notice when the readme of its box, the door `codescout.doc.*` or the helper changes. The
scanner is a function that the test also runs on planted folders, so a scanner that finds nothing
cannot pass.

This test enforces only that a test file exists. Keeping the verb alive stays with the person who
changes the box: when a readme changes its fields or statuses, run the box's verb tests, and
delete a verb that has no use left together with its test.

A hyphen in a key or a verb becomes `_` in the test file name (`measure-usage` is
`test_box_residuals_measure_usage.py`). `check.py` is a verb like the others.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def missing_tests(scripts, tests):
    """The test file names that a verb of `scripts` needs and `tests` does not hold.

    A verb of a box is `scripts/<key>/<verb>.py` and needs `test_box_<key>_<verb>.py`. A root verb
    is `scripts/<verb>.py` and needs `test_box_root_<verb>.py`.
    """
    missing = []
    verbs = [(v.parent.name, v) for v in Path(scripts).glob("*/*.py")]
    verbs += [("root", v) for v in Path(scripts).glob("*.py")]
    for owner, verb in sorted(verbs, key=lambda item: str(item[1])):
        name = f"test_box_{owner}_{verb.stem}.py".replace("-", "_")
        if not (Path(tests) / name).is_file():
            missing.append(name)
    return missing


def test_every_verb_of_this_repository_has_its_test():
    assert missing_tests(ROOT / ".codescout" / "scripts", ROOT / "tests") == []


def test_the_scanner_finds_a_verb_without_a_test_and_accepts_one_with_it(tmp_path):
    scripts, tests = tmp_path / "scripts", tmp_path / "tests"
    (scripts / "box-one").mkdir(parents=True)
    tests.mkdir()
    (scripts / "box-one" / "do-it.py").write_text("")
    (scripts / "box-one" / "__pycache__").mkdir()
    assert missing_tests(scripts, tests) == ["test_box_box_one_do_it.py"]
    (tests / "test_box_box_one_do_it.py").write_text("")
    assert missing_tests(scripts, tests) == []
def test_a_root_verb_needs_a_test_named_for_the_root(tmp_path):
    scripts, tests = tmp_path / "scripts", tmp_path / "tests"
    scripts.mkdir()
    tests.mkdir()
    (scripts / "re-point.py").write_text("")
    assert missing_tests(scripts, tests) == ["test_box_root_re_point.py"]
    (tests / "test_box_root_re_point.py").write_text("")
    assert missing_tests(scripts, tests) == []

