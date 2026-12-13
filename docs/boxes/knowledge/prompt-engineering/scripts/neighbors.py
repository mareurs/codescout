"""Print the entries within N hops of one entry, in one direction or both.

    codescout box <address> neighbors <key or word> [--in | --out | --both] [--rel <rel>]... [--depth N]

Read-only. Breadth-first from the entry, default `--both` and `--depth 1` (1 to 5). Two different direction flags mean `--both`, and the first line says so. Each edge is printed once as
`<src> --<rel>--> <dst>`, then a blank line and `<key>: <title>` once per entry. `--rel` repeats and replaces the
default rels (part_of, provides, requires, conflicts_with); `--rel any` walks every edge, citations included.
The walk reads at most 200 entries and says so when it stops. A negative result names what it searched.
A refusal (`NOT DONE — <reason>`, exit 2): an unknown key or word, a bad argument, a depth outside 1 to 5.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))

import codescout  # noqa: E402
import promptgraph as pg  # noqa: E402

SPEC = [
    (("key",), {}),
    (("--in",), {"dest": "directions", "action": "append_const", "const": "in"}),
    (("--out",), {"dest": "directions", "action": "append_const", "const": "out"}),
    (("--both",), {"dest": "directions", "action": "append_const", "const": "both"}),
    (("--rel",), {"action": "append", "default": []}),
    (("--depth",), {"type": int, "default": 1}),
]


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    try:
        ns = pg.parse(args, SPEC)
        if not 1 <= ns.depth <= 5:
            raise pg.Refused(f"--depth must be 1 to 5, and {ns.depth} was given")
        rels = pg.rels_of(ns.rel)
        graph = pg.Graph()
        key = pg.resolve(ns.key, codescout.box.key(), graph)
        if key != ns.key:
            print(f'neighbors of {key} (matched "{ns.key}")')
        direction = "both"
        if len(set(ns.directions or [])) > 1:
            print("more than one of --in, --out, --both was given: walking both directions")
        elif ns.directions:
            direction = ns.directions[0]
        edges, truncated = pg.walk(graph, key, direction, rels, ns.depth)
        if not edges:
            print(pg.none_found(key, direction, rels, ns.depth))
        else:
            print("\n".join(pg.render(edges, graph)))
        if truncated:
            print(pg.budget_line())
        return 0
    except pg.Refused as e:
        print(f"{pg.REFUSAL}{e}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
