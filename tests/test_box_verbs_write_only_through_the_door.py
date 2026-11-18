"""A box verb writes only through the door: it never opens a file for writing.

`codescout box <key> <verb>` runs a script from `.codescout/scripts/<key>/`. A verb creates its
entries with `codescout.doc.create`, which goes through the write door and records what it made.
A verb that wrote a file itself would skip the door, the key check and the commit step. This test
scans every script's source for the calls that write, and the scanner is exercised on a planted
verb so a scanner that matches nothing cannot pass.

Scanned beyond the minimum: `os.remove`, `os.unlink`, `os.makedirs`, `os.mkdir`, `Path.mkdir`,
`.touch(`, `os.system`, `os.popen`, `subprocess` and `shutil`. It is a text scan, not a proof: a
call built from strings (`getattr`) is not seen.
"""
import re
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / ".codescout" / "scripts"

PLAIN_PATTERNS = [
    r"\.write_text\(",
    r"\.write_bytes\(",
    r"\bos\.replace\(",
    r"\bos\.rename\(",
    r"\bos\.remove\(",
    r"\bos\.unlink\(",
    r"\bos\.makedirs\(",
    r"\bos\.mkdir\(",
    r"\.mkdir\(",
    r"\.touch\(",
    r"\bos\.system\(",
    r"\bos\.popen\(",
    r"\bshutil\b",
    r"\bsubprocess\b",
]
# `open(` or `io.open(` / `Path.open(` / `.open(` with a write mode: positional or `mode=`.
OPEN_CALL = re.compile(r"\bopen\(([^)]*)\)")
WRITE_MODE = re.compile(r"""["'][rbt]*[wax+][rbt+]*["']""")


def violations(source):
    """Return the lines of `source` that write a file other than through the door."""
    found = []
    for number, line in enumerate(source.splitlines(), start=1):
        code = line.split("#", 1)[0]
        hit = any(re.search(p, code) for p in PLAIN_PATTERNS)
        if not hit:
            for call in OPEN_CALL.finditer(code):
                if WRITE_MODE.search(call.group(1)):
                    hit = True
        if hit:
            found.append(f"{number}: {line.strip()}")
    return found


def scan(root):
    """Map each verb path under `root` to its violations; only the verbs with some are kept."""
    out = {}
    for path in sorted(Path(root).rglob("*.py")):
        bad = violations(path.read_text(encoding="utf-8"))
        if bad:
            out[str(path)] = bad
    return out


def test_no_verb_opens_a_file_for_writing():
    assert SCRIPTS.is_dir(), f"{SCRIPTS} does not exist"
    assert list(SCRIPTS.rglob("*.py")), "no verb found to scan"
    assert scan(SCRIPTS) == {}


def test_the_scanner_catches_a_planted_verb(tmp_path):
    verb = tmp_path / "box" / "bad.py"
    verb.parent.mkdir()
    verb.write_text("from pathlib import Path\nPath('x').write_text('y')\n", encoding="utf-8")
    assert list(scan(tmp_path)) == [str(verb)]


def test_the_scanner_catches_each_listed_write_form():
    forms = [
        "open('f', 'w')",
        "open('f', 'a')",
        "open('f', mode='x')",
        "open('f', 'r+')",
        "open('f', 'wb')",
        "p.write_bytes(b'')",
        "os.replace(a, b)",
        "os.rename(a, b)",
        "os.remove(a)",
        "os.unlink(a)",
        "os.makedirs(a)",
        "os.mkdir(a)",
        "p.mkdir()",
        "p.touch()",
        "os.system('echo > f')",
        "shutil.copy(a, b)",
        "import subprocess",
    ]
    for form in forms:
        assert violations(form + "\n"), form


def test_the_scanner_lets_reads_and_comments_through():
    clean = [
        "open('f')",
        "open('f', 'r')",
        "open('f', 'rb')",
        "open('f', encoding='utf-8')",
        "# p.write_text('x') is what a verb must not do",
        "text = p.read_text()",
    ]
    for line in clean:
        assert violations(line + "\n") == [], line
