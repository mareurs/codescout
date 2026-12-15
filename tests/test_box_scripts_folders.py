"""The verb folders of the boxes are found at any depth, and the three users of the walk share it.

`scripts/box_scripts_folders.py` is the one discovery for the Python lane and the two guards of the
verbs. A box holds groups of collections (`docs/boxes/harness/evals/context-miner/`), so a
collection's `scripts/` folder is not always two levels below `docs/boxes/`.
"""
import importlib.util
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from box_scripts_folders import scripts_folders  # noqa: E402


def _load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "tests" / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _tree(base, rels):
    for rel in rels:
        (base / rel).mkdir(parents=True, exist_ok=True)


def test_a_verb_folder_of_a_nested_collection_is_found_and_one_under_support_is_not(tmp_path):
    _tree(tmp_path, [
        "scripts", "b/scripts", "b/c/scripts", "h/evals/cm/scripts",
        # Not verb folders: below `files`, `tests`, a hidden folder or another `scripts`.
        "h/evals/cm/files/k/scripts", "h/evals/cm/scripts/tests/scripts", "h/evals/cm/scripts/lib/scripts",
        "h/evals/cm/tests/scripts", "h/evals/cm/.hidden/scripts", "h/files/scripts", ".dot/scripts",
        # The box named `scripts` is the root verbs folder, not a box to walk.
        "scripts/scripts", "scripts/x/scripts",
    ])
    # A `scripts` that is a file is no folder.
    (tmp_path / "b" / "d").mkdir()
    (tmp_path / "b" / "d" / "scripts").write_text("")
    rel = [p.relative_to(tmp_path).as_posix() for p in scripts_folders(tmp_path)]
    assert rel == ["b/c/scripts", "b/scripts", "h/evals/cm/scripts", "scripts"]


def test_no_boxes_folder_has_no_verb_folders(tmp_path):
    assert scripts_folders(tmp_path / "absent") == []


def test_the_guards_and_the_lane_see_a_verb_of_a_nested_collection(tmp_path):
    folder = tmp_path / "h" / "evals" / "cm" / "scripts"
    folder.mkdir(parents=True)
    (folder / "v.py").write_text("open(p, 'w')\n")
    have_tests = _load("test_box_verbs_have_tests")
    door = _load("test_box_verbs_write_only_through_the_door")
    assert have_tests.verbs(tmp_path) == ["h/evals/cm/scripts/v.py"]
    assert have_tests.missing_tests(tmp_path) == ["h/evals/cm/scripts/tests/test_v.py"]
    flagged = {k: v for f in door.scripts_folders(tmp_path) for k, v in door.scan(f).items()}
    assert list(flagged) == [str(folder / "v.py")]
