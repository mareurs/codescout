"""Tests for the schema of the `frictions` collection: the inbox tier and the `fr` of each entry.

They read the readme and the entries as text, with no YAML library, so a change to the frontmatter
shows up here as a changed line.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
COLLECTION = ROOT / "docs" / "boxes" / "quality" / "frictions"
README = COLLECTION / "readme.md"
TEMPLATE = ROOT / "docs" / "trackers" / "frictions" / "entry-template.md"
LABELS = ["**Query:**", "**Window:**", "**Corpus:**", "**Recovery sample:**"]


def frontmatter(path):
    text = path.read_text(encoding="utf-8")
    assert text.startswith("---\n"), f"{path.name} has no frontmatter"
    return text[4 : text.index("\n---\n", 4)]


def entries():
    found = sorted(COLLECTION.glob("2026-11-10-*.md"))
    assert len(found) == 16, f"expected 16 entries, found {len(found)}"
    return found


def test_the_readme_declares_the_inbox_tier():
    front = frontmatter(README)
    assert re.search(r"^initial_status: inbox$", front, re.M)
    assert re.search(r"^commit: batched$", front, re.M)
    assert re.search(r"^  inbox: open$", front, re.M)
    assert re.search(r"^  duplicate: terminal$", front, re.M)
    # Two-space indent: a field name under `fields:` (nothing else in the frontmatter is named so).
    for name in ("fr", "session"):
        assert re.search(rf"^  {name}:$", front, re.M), f"fields lacks {name}"


def test_the_template_names_the_four_evidence_labels():
    # The readme cites the template by its document key.
    template_link = rf"\[\[{re.escape(TEMPLATE.stem)}(?:\|[^\]\n]+)?\]\]"
    assert re.search(template_link, README.read_text(encoding="utf-8")), (
        f"the readme does not cite [[{TEMPLATE.stem}]]"
    )
    text = TEMPLATE.read_text(encoding="utf-8")
    template = text.split("## Template for new entries", 1)[1]
    for label in LABELS:
        assert label in template, f"the template lacks {label}"


def test_every_entry_fr_matches_its_first_heading():
    seen = []
    for path in entries():
        text = path.read_text(encoding="utf-8")
        heading = re.search(r"^## (FR-\d+) — ", text, re.M)
        assert heading, f"{path.name} has no FR heading"
        field = re.search(r"^fr: (\S+)$", frontmatter(path), re.M)
        assert field, f"{path.name} has no fr field"
        assert field.group(1) == heading.group(1), path.name
        seen.append(field.group(1))
    assert sorted(seen, key=lambda s: int(s[3:])) == [f"FR-{n}" for n in range(1, 17)]
