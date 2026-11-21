"""The albert-feedback ledger cites a friction by its entry key, not by an evidence-file path.

The files are read as text, as `tests/test_box_frictions_schema.py` reads its ledger: no YAML
library, and no catalog.
"""
import functools
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LEDGER = ROOT / "docs/trackers/ledgers/albert-feedback"
TRACKERS = ROOT / "docs/trackers"
OLD_FOLDER = "docs/trackers/frictions/"
ENTRY_KEY = re.compile(r"\[\[(\d{4}-\d{2}-\d{2}-[^\]\s]+)\]\]")


def status_of(text):
    """The `status:` value of the frontmatter block, or None."""
    lines = text.splitlines()
    if not lines or lines[0] != "---":
        return None
    for line in lines[1:]:
        if line == "---":
            return None
        if line.startswith("status:"):
            return line.split(":", 1)[1].strip().strip("'\"")
    return None


def known_entries():
    found = {}
    for path in sorted(LEDGER.glob("*.md")):
        if path.name == "readme.md":
            continue
        text = path.read_text(encoding="utf-8")
        if status_of(text) == "known":
            found[path.name] = text
    return found


@functools.cache
def tracker_keys():
    return {path.stem for path in TRACKERS.rglob("*.md")}

def key_exists(key):
    """An entry key is the file name of a document under docs/trackers/, whatever its collection."""
    return key in tracker_keys()


def missing_keys(entries):
    """(file name, key) for each `[[key]]` of the given entry texts that names no entry."""
    return [
        (name, key)
        for name, text in entries.items()
        for key in ENTRY_KEY.findall(text)
        if not key_exists(key)
    ]


def test_the_ledger_rules_cite_a_friction_by_key():
    text = (LEDGER / "readme.md").read_text(encoding="utf-8")
    assert OLD_FOLDER not in text
    assert "[[" in text


def test_no_known_entry_cites_the_old_friction_folder():
    entries = known_entries()
    assert entries, "the ledger holds no `known` entry; the status reader found none"
    citing = [name for name, text in entries.items() if OLD_FOLDER in text]
    assert citing == []


def test_a_key_cited_by_a_known_entry_exists():
    assert missing_keys(known_entries()) == []


def test_the_key_pattern_reads_any_year():
    text = "see [[2027-01-05-a-b]] and [[2026-11-10-c-d]]"
    assert ENTRY_KEY.findall(text) == ["2027-01-05-a-b", "2026-11-10-c-d"]


def test_a_key_of_another_collection_is_not_missing():
    # A residuals entry: a valid citation, though it is no friction.
    key = "2026-11-18-a-doc-call-through-the-door-leaves-no-row-in-usage-db"
    assert missing_keys({"x.md": f"see [[{key}]]"}) == []


def test_a_key_that_names_no_entry_is_missing():
    assert missing_keys({"x.md": "see [[2026-11-10-no-such-entry]]"}) == [
        ("x.md", "2026-11-10-no-such-entry")
    ]
