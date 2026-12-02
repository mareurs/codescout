#!/usr/bin/env python3
"""Render the project map for the find test from a repository tree. Pure on its input.

    make_map.py <repo-root> [entry-points-text]

The reference of `src/map/mod.rs`: the Rust `render` must produce the same text for the
same tree (the golden tests in that file were produced by this script). The rule is the
one in docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md ("The map"):
one row per question, at most 8 rows, at most 500 characters. Row order: memory rows,
box rows, the `N more` row, the project row, the last row.
"""
import pathlib, re, sys

BUDGET, MAX_ROWS, MEMORY_CAP = 500, 8, 3
# The `N more` row names at most NAMES_CAP collections, while the map stays within NAMES_BUDGET.
NAMES_CAP, NAMES_BUDGET = 3, 420
HEADER = "Project map (read before searching):"
LAST_ROW = "anything else to record: codescout box add"
# The root ledger is the collection `runtime/runtime`; `codescout box add` refuses without it.
ROOT_LEDGER = "runtime/runtime"
NO_LEDGER_ROW = "boxes: run codescout box; it says how to make the root ledger"
MEMORY_ROWS = [
    ("commands", "development-commands"),
    ("traps", "gotchas"),
    ("architecture", "architecture"),
    ("conventions", "conventions"),
    ("glossary", "domain-glossary"),
    ("overview", "project-overview"),
]
# (question, template, collection names that answer it, preferred name)
BOX_ROWS = [
    ("bugs", "issues", ["bugs", "issues"], "bugs"),
    ("decisions", "adr", ["adr"], "adr"),
    ("frictions", None, ["frictions"], "frictions"),
]


def readme_of(coll):
    """The text of the collection readme (`readme.md`, any case), or None when there is none."""
    for f in sorted(coll.iterdir()):
        if f.is_file() and f.name.lower() == "readme.md":
            return f.read_text()
    return None


def entry_count(coll):
    """The number of `.md` files directly in the folder, readme and links not counted."""
    return sum(
        1
        for f in coll.iterdir()
        if f.suffix == ".md" and f.name.lower() != "readme.md" and f.is_file() and not f.is_symlink()
    )


def collections(root):
    """[(address, key, template, entries)] for every live `docs/boxes/<box>/<coll>`, in address order.

    A collection is a sub-folder of a box that holds a readme; a collection whose readme has an
    `ended:` key is dropped. Mirrors `gather` in src/map/gather.rs.
    """
    out = []
    base = root / "docs" / "boxes"
    for box in sorted(p for p in base.iterdir() if p.is_dir()) if base.exists() else []:
        for c in sorted(p for p in box.iterdir() if p.is_dir()):
            text = readme_of(c)
            if text is None or re.search(r"^ended:\s*\S", text, re.M):
                continue
            m = re.search(r"^template:\s*(\S+)", text, re.M)
            template = m.group(1) if m else None
            out.append((f"{box.name}/{c.name}", c.name, template, entry_count(c)))
    return out


def pick(cols, template, names, preferred):
    hits = [c for c in cols if (template and c[2] == template) or c[1] in names]
    return next((c for c in hits if c[1] == preferred), hits[0] if hits else None)


def assemble(rows):
    return HEADER + "".join(f"\n- {r}" for r in rows)


def more_row(rest, names):
    if not names:
        return f"{rest} more collections: codescout box"
    return f"{rest} more: {', '.join(names)} (codescout box)"


def name_largest(rows, at, rest, unrowed):
    """The settled rows as text, the row at `at` naming the largest of `unrowed`."""
    # Stable sort: equal counts keep the address order.
    largest = sorted((c for c in unrowed if c[3] > 0 and c[0] != ROOT_LEDGER), key=lambda c: -c[3])
    text = assemble(rows)
    names = []
    for c in largest[:NAMES_CAP]:
        names.append(c[0])
        rows[at] = more_row(rest, names)
        longer = assemble(rows)
        if len(longer) > NAMES_BUDGET:
            break
        text = longer
    return text


def render(root, entry_points=None):
    root = pathlib.Path(root)
    mem = root / ".codescout" / "memories"
    topics = {p.stem for p in mem.glob("*.md")} if mem.exists() else set()
    fixed = [(label, t) for label, t in MEMORY_ROWS if t in topics]
    memory = [f"{label}: memory {t}" for label, t in fixed[:MEMORY_CAP]]
    shown = {t for _, t in fixed[:MEMORY_CAP]}
    other = len(topics - shown)
    if other:
        memory.append(f'{other} more topics: memory(action="list")')

    cols = collections(root)
    last_row = LAST_ROW if any(c[0] == ROOT_LEDGER for c in cols) else NO_LEDGER_ROW
    picked = []
    for label, template, names, preferred in BOX_ROWS:
        hit = pick(cols, template, names, preferred)
        if hit and all(hit[0] != p[1][0] for p in picked):
            picked.append((label, hit))
    project = None
    if entry_points and entry_points.split():
        project = "entry points: " + " ".join(entry_points.split())

    while True:
        rows = list(memory)
        rows += [f"{label}: codescout box {c[0]}" for label, c in picked]
        rest = len(cols) - len(picked)
        more_at = len(rows)
        if rest > 0:
            rows.append(more_row(rest, []))
        if project:
            rows.append(project)
        rows.append(last_row)
        text = assemble(rows)
        if len(rows) <= MAX_ROWS and len(text) <= BUDGET:
            if rest <= 0:
                return text
            # Names come after the rows are settled, so they never cost a row.
            rowed = {c[0] for _, c in picked}
            return name_largest(rows, more_at, rest, [c for c in cols if c[0] not in rowed])
        if project:
            project = None
        elif picked:
            picked.pop()
        else:
            # Unreachable at these bounds: with every box row and the project row gone, the three
            # named memory rows, `N more topics`, `N more collections` and the last row are six
            # rows and well under the budget. A memory row is never dropped, since one dropped
            # without a count would hide a topic. Header and last row only is the safe answer.
            assert False, f"memory rows alone exceed the map bounds: {text}"
            return assemble([last_row])


if __name__ == "__main__":
    print(render(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None))
