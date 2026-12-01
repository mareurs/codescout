#!/usr/bin/env python3
"""Render the project map for the find test from a repository tree. Pure on its input.

    make_map.py <repo-root>

The rule is the one in docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md
("The map"): one row per question, at most 8 rows, at most 500 characters.
The Rust implementation must produce the same text for the same tree.
"""
import pathlib, sys

BUDGET, MAX_ROWS = 500, 8
MEMORY_ROWS = [("commands", "development-commands"), ("traps", "gotchas")]
# (question, collection names that answer it, in preference order)
BOX_ROWS = [("bugs", ["bugs", "issues"]), ("decisions", ["adr"]), ("frictions", ["frictions"])]


def collections(root):
    """Address -> collection dir, for every `docs/boxes/<box>/<coll>` that holds a readme."""
    out = {}
    base = root / "docs" / "boxes"
    for box in sorted(p for p in base.iterdir() if p.is_dir()) if base.exists() else []:
        subs = sorted(p for p in box.iterdir() if p.is_dir())
        for c in subs or [box]:
            out[f"{box.name}/{c.name}" if c is not box else box.name] = c
    return out


def render(root):
    root = pathlib.Path(root)
    rows = []
    mem = root / ".codescout" / "memories"
    for label, topic in MEMORY_ROWS:
        if (mem / f"{topic}.md").exists():
            rows.append(f"{label}: memory {topic}")
    cols = collections(root)
    used = set()
    for label, names in BOX_ROWS:
        hit = next((a for n in names for a in cols if a.rsplit("/", 1)[-1] == n), None)
        if hit:
            rows.append(f"{label}: codescout box {hit}")
            used.add(hit)
    rest = len(cols) - len(used)
    if rest > 0:
        rows.append(f"{rest} more collections: codescout box")
    rows = rows[:MAX_ROWS]
    text = "Project map (read before searching):\n" + "\n".join(f"- {r}" for r in rows)
    assert len(text) <= BUDGET, (len(text), text)
    return text


if __name__ == "__main__":
    print(render(sys.argv[1]))
