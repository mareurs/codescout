"""The albert-feedback ledger cites a friction by its entry key, not by an evidence-file path.

The files are read as text, as `tests/test_box_frictions_schema.py` reads its ledger: no YAML
library, and no catalog.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LEDGER = ROOT / "docs/trackers/ledgers/albert-feedback"
FRICTIONS = ROOT / "docs/trackers/ledgers/frictions"
OLD_FOLDER = "docs/trackers/frictions/"
FRICTION_KEY = re.compile(r"\[\[(2026-[^\]\s]+)\]\]")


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


def test_the_ledger_rules_cite_a_friction_by_key():
    text = (LEDGER / "readme.md").read_text(encoding="utf-8")
    assert OLD_FOLDER not in text
    assert "[[" in text


def test_no_known_entry_cites_the_old_friction_folder():
    entries = known_entries()
    assert entries, "the ledger holds no `known` entry; the status reader found none"
    citing = [name for name, text in entries.items() if OLD_FOLDER in text]
    assert citing == []


def test_a_friction_key_cited_by_a_known_entry_exists():
    missing = []
    for name, text in known_entries().items():
        for key in FRICTION_KEY.findall(text):
            if not (FRICTIONS / f"{key}.md").is_file():
                missing.append((name, key))
    assert missing == []
