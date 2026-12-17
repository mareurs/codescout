"""A box verb writes only through the door: it never opens a file for writing.

`codescout box <key> <verb>` runs a script from a `scripts/` folder of `docs/boxes/`. A verb creates its
entries with `codescout.doc.create`, which goes through the write door and records what it made.
A verb that wrote a file itself would skip the door, the key check and the commit step. This test
walks the syntax tree of every script, outside the `tests/` folders, and flags the calls that write. The scanner is a function
the test also runs on planted verbs, so a scanner that matches nothing cannot pass.

Flagged: `open`, `io.open`, `codecs.open`, `Path.open` and any other `.open(` whose mode is not a
read-only constant (a variable mode is a violation; no mode is a read); `os.open` unless its flags
are `os.O_RDONLY`; `.write_text`, `.write_bytes`, `.mkdir`, `.touch`, `.unlink`, `.rename`, `.rmdir` on any receiver
(`.replace` is not flagged: it is `str.replace` as often as not); `os.replace`, `os.rename`,
`os.remove`, `os.unlink`, `os.makedirs`, `os.mkdir`, `os.system`, `os.popen`, `os.truncate`,
`os.write`, `os.fdopen`, `os.removedirs`, `os.rmdir`, `os.chmod`; an `open(**kw)` call; any use
of `shutil` or `subprocess`; `from os import` of one of those names; a source that does not parse.
Not seen: a call built from strings (`getattr(os, name)`), or an alias (`o = os`).
"""
import ast
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
BOXES = ROOT / "docs" / "boxes"
sys.path.insert(0, str(ROOT / "scripts"))
from box_scripts_folders import scripts_folders  # noqa: E402,F401  (the one walk, at any depth)

ATTRIBUTE_CALLS = {"write_text", "write_bytes", "mkdir", "touch", "unlink", "rename", "rmdir"}
OS_NAMES = {
    "replace", "rename", "remove", "unlink", "makedirs", "mkdir", "system", "popen", "open",
    "truncate", "write", "fdopen", "removedirs", "rmdir", "chmod",
}
BANNED_MODULES = {"shutil", "subprocess"}
MODE_LETTERS = set("wax+")
OPEN_MODULES = {"io", "codecs"}


def _mode_is_write(node):
    """True unless `node` is a constant string with none of w, a, x, +."""
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return bool(MODE_LETTERS & set(node.value))
    return True


def _keyword(call, name):
    for kw in call.keywords:
        if kw.arg == name:
            return kw.value
    return None


def _open_violation(call):
    func = call.func
    is_open = (isinstance(func, ast.Name) and func.id == "open") or (
        isinstance(func, ast.Attribute) and func.attr == "open"
    )
    if is_open and any(kw.arg is None for kw in call.keywords):
        return "open with **kwargs: its mode is not visible"
    if isinstance(func, ast.Name) and func.id == "open":
        positional = 1
    elif isinstance(func, ast.Attribute) and func.attr == "open":
        if isinstance(func.value, ast.Name) and func.value.id == "os":
            flags = call.args[1] if len(call.args) > 1 else _keyword(call, "flags")
            if flags is None or ast.unparse(flags) != "os.O_RDONLY":
                return "os.open without os.O_RDONLY"
            return None
        # `io.open(path, mode)` takes the mode second; `Path(p).open(mode)` takes it first.
        is_module = isinstance(func.value, ast.Name) and func.value.id in OPEN_MODULES
        positional = 1 if is_module else 0
    else:
        return None
    mode = call.args[positional] if len(call.args) > positional else _keyword(call, "mode")
    if mode is not None and _mode_is_write(mode):
        return "open with a mode that is not a read-only constant"
    return None


def violations(source):
    """Return `line: what` for each write in `source`; an unparsable source is one violation."""
    try:
        tree = ast.parse(source)
    except (SyntaxError, ValueError) as e:
        return [f"source does not parse: {e}"]
    found = []
    for node in ast.walk(tree):
        what = None
        if isinstance(node, ast.Call):
            what = _open_violation(node)
            func = node.func
            if what is None and isinstance(func, ast.Attribute):
                owner = func.value
                if func.attr in ATTRIBUTE_CALLS:
                    what = f".{func.attr}()"
                elif isinstance(owner, ast.Name) and owner.id == "os" and func.attr in OS_NAMES - {"open"}:
                    what = f"os.{func.attr}()"
        elif isinstance(node, ast.Attribute):
            if isinstance(node.value, ast.Name) and node.value.id in BANNED_MODULES:
                what = f"{node.value.id}.{node.attr}"
        elif isinstance(node, ast.Import):
            banned = [a.name for a in node.names if a.name.split(".")[0] in BANNED_MODULES]
            if banned:
                what = f"import {banned[0]}"
        elif isinstance(node, ast.ImportFrom):
            module = (node.module or "").split(".")[0]
            if module in BANNED_MODULES:
                what = f"from {module} import"
            elif module == "os":
                names = [a.name for a in node.names if a.name in OS_NAMES or a.name == "*"]
                if names:
                    what = f"from os import {names[0]}"
        if what:
            found.append(f"{getattr(node, 'lineno', 0)}: {what}")
    return sorted(set(found))


def scan(root):
    """Map each verb path under `root` to its violations; only the verbs with some are kept."""
    out = {}
    for path in sorted(Path(root).rglob("*.py")):
        if "tests" in path.relative_to(root).parts[:-1]:
            continue
        bad = violations(path.read_text(encoding="utf-8"))
        if bad:
            out[str(path)] = bad
    return out


WRITE_FORMS = {
    "open w": "open('f', 'w')",
    "open a": "open('f', 'a')",
    "open mode kw": "open('f', mode='x')",
    "open r+": "open('f', 'r+')",
    "open wb": "open('f', 'wb')",
    "open nested call in the path": "open(str(p), 'w')",
    "open join in the path": "open(os.path.join(d, 'f'), 'w')",
    "open variable mode": "with open(p, mode) as f:\n    pass",
    "open variable mode kw": "open(p, mode=m)",
    "open split over lines": "open(\n    p,\n    'a',\n)",
    "io.open w": "import io\nio.open(p, 'w')",
    "Path.open w": "Path(p).open('w')",
    "Path.open variable": "Path(p).open(m)",
    "os.open write flags": "os.open(p, os.O_WRONLY | os.O_CREAT)",
    "os.open without flags": "os.open(p)",
    "write_text": "p.write_text('y')",
    "write_bytes": "p.write_bytes(b'')",
    "os.replace": "os.replace(a, b)",
    "os.rename": "os.rename(a, b)",
    "os.remove": "os.remove(a)",
    "os.unlink": "os.unlink(a)",
    "os.makedirs": "os.makedirs(a)",
    "os.mkdir": "os.mkdir(a)",
    "attribute unlink": "p.unlink()",
    "attribute rename": "p.rename(q)",
    "attribute rmdir": "p.rmdir()",
    "os.truncate": "os.truncate(p, 0)",
    "os.write": "os.write(fd, b'x')",
    "os.fdopen": "os.fdopen(fd, 'w')",
    "os.removedirs": "os.removedirs(a)",
    "os.rmdir": "os.rmdir(a)",
    "os.chmod": "os.chmod(a, 0o600)",
    "open kwargs": "open(p, **kw)",
    "mkdir": "p.mkdir()",
    "touch": "p.touch()",
    "os.system": "os.system('echo > f')",
    "os.popen": "os.popen('echo > f')",
    "shutil call": "import shutil\nshutil.copy(a, b)",
    "from shutil": "from shutil import copy",
    "subprocess": "import subprocess",
    "from os import replace": "from os import replace",
    "from os import remove as r": "from os import remove as r",
    "does not parse": "def broken(:\n",
}

READ_FORMS = {
    "open one arg": "open('a')",
    "open r": "open(p, 'r')",
    "open rb": "open(p, 'rb')",
    "open rt with encoding": "open(p, 'rt', encoding='utf-8')",
    "open encoding only": "open(p, encoding='utf-8')",
    "open mode kw r": "open(p, mode='r')",
    "Path.open r": "Path(p).open('r')",
    "Path.open none": "Path(p).open()",
    "os.open read only": "os.open(p, os.O_RDONLY)",
    "read_text": "text = p.read_text()",
    "str.replace": "name = s.replace('a', 'b')",
    "from os import path": "from os import path",
    "state saved through the helper, read back with open": (
        "from codescout import box\n"
        "box.save_state('cursor', '5')\n"
        "text = open(os.path.join(box.state_dir(), 'cursor'), encoding='utf-8').read()"
    ),
    "comment": "# p.write_text('x') is what a verb must not do\n",
}


def test_no_verb_opens_a_file_for_writing():
    folders = scripts_folders(BOXES)
    assert folders, f"no scripts/ folder below {BOXES}"
    assert [p for f in folders for p in f.rglob("*.py")], "no verb found to scan"
    assert {k: v for f in folders for k, v in scan(f).items()} == {}


def test_the_scripts_folders_are_the_roots_a_boxs_and_a_collections(tmp_path):
    for rel in ("scripts", "b/scripts", "b/c/scripts", "b/c/files"):
        (tmp_path / rel).mkdir(parents=True)
    assert scripts_folders(tmp_path) == [
        tmp_path / "b" / "c" / "scripts",
        tmp_path / "b" / "scripts",
        tmp_path / "scripts",
    ]


def test_the_scanner_catches_a_planted_verb(tmp_path):
    verb = tmp_path / "box" / "bad.py"
    verb.parent.mkdir()
    verb.write_text("from pathlib import Path\nPath('x').write_text('y')\n", encoding="utf-8")
    assert list(scan(tmp_path)) == [str(verb)]


def test_a_test_folder_of_a_box_is_not_scanned(tmp_path):
    for folder in (tmp_path / "k" / "tests", tmp_path / "tests"):
        folder.mkdir(parents=True)
        (folder / "test_x.py").write_text("open('f', 'w')\n", encoding="utf-8")
    assert scan(tmp_path) == {}


def test_the_scanner_catches_each_write_form():
    for name, source in WRITE_FORMS.items():
        assert violations(source + "\n"), name


def test_the_scanner_lets_each_read_form_through():
    for name, source in READ_FORMS.items():
        assert violations(source + "\n") == [], name


def test_an_unparsable_verb_is_reported_not_a_crash(tmp_path):
    (tmp_path / "broken.py").write_text("def broken(:\n", encoding="utf-8")
    report = scan(tmp_path)
    assert len(report) == 1
    assert "does not parse" in next(iter(report.values()))[0]
