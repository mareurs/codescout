"""The adr template declares the schema, fits the readme budget and stays repository-neutral."""

import re
from pathlib import Path

TEMPLATE = Path(__file__).resolve().parent.parent / ".codescout" / "box" / "templates" / "adr" / "readme.md"
README = Path(__file__).resolve().parent.parent / "docs" / "trackers" / "ledgers" / "adr" / "readme.md"
RESERVED = [
    "entry_kind",
    "status_since",
    "created",
    "closed",
    "revisit_by",
    "valid",
    "log",
    "anchors",
]


def _split(path=TEMPLATE):
    text = path.read_text(encoding="utf-8")
    assert text.startswith("---\n")
    head, sep, body = text[4:].partition("\n---\n")
    assert sep, "no closing frontmatter fence"
    return head.splitlines(), body


def _frontmatter():
    """Top-level keys to scalar text, or to the list of indented lines under them."""
    lines, _ = _split()
    out = {}
    key = None
    for line in lines:
        if not line.strip():
            continue
        if not line.startswith((" ", "-")):
            k, _, v = line.partition(":")
            key = k.strip()
            out[key] = v.strip() if v.strip() else []
        elif isinstance(out.get(key), list):
            out[key].append(line.strip())
    return out


def test_frontmatter_declares_the_schema():
    fm = _frontmatter()
    assert fm["lifetime"] == "ledger"
    assert fm["entry_kinds"] == ["- decision", "- proposal"]
    statuses = {}
    for item in fm["statuses"]:
        k, _, v = item.partition(":")
        statuses[k.strip()] = v.strip()
    assert statuses == {
        "proposed": "deferred",
        "accepted": "open",
        "adopted": "terminal",
        "superseded": "terminal",
        "dropped": "terminal",
    }
    assert [k for k, v in statuses.items() if v == "deferred"] == ["proposed"]
    assert fm["initial_status"] == "accepted"
    assert fm["commit"] == "new-entries"
    assert fm["key_style"] == "dated"


def test_no_reserved_key_is_a_field():
    fm = _frontmatter()
    names = [item.split(":")[0].strip() for item in fm["fields"]]
    assert {"confidence", "source"} <= set(names)
    for key in RESERVED:
        assert key not in names, key
    lines, _ = _split()
    assert "  confidence: {type: enum, values: [high, medium, low]}" in lines
    assert "  source: {type: scalar}" in lines


def test_body_fits_the_readme_budget():
    _, body = _split()
    assert len(body.encode("utf-8")) <= 2000


def test_the_box_readme_body_fits_the_budget():
    _, body = _split(README)
    assert len(body.encode("utf-8")) <= 2000


def test_body_teaches_how_to_file_a_proposal_and_how_to_amend():
    for path in (TEMPLATE, README):
        _, body = _split(path)
        assert "`add --kind proposal --status proposed`" in body, path
        assert '`{"fields": {"revisit_by": "YYYY-MM-DD"}}`' in body, path
        assert "a dated paragraph under `## Amendments`, with the reason." in body, path


def test_entry_template_has_no_level_two_heading():
    _, body = _split()
    _, sep, tail = body.partition("## Entry template")
    assert sep
    for line in tail.splitlines():
        assert not line.startswith("## "), line
    for label in [
        "**Decision:**",
        "**Scope:**",
        "**Context:**",
        "**Alternatives considered:**",
        "**Consequences:**",
        "**Change scenarios absorbed:**",
        "**Revisit-when:**",
        "**Evidence:**",
    ]:
        assert label in tail, label


def test_body_names_the_line_limit_and_the_unanchored_line():
    _, body = _split()
    match = re.search(r"Anchor line limit: (\d+)\.", body)
    assert match and match.group(1) == "500"
    assert "**Unanchored:**" in body


def test_body_is_repository_neutral():
    _, body = _split()
    for word in ["codescout", "docs/adrs", "src/"]:
        assert word not in body, word
