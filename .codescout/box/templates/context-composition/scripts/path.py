"""Print the shortest chain of edges between two entries, crossing edges in either direction.

    codescout box <address> path <from> <to> [--rel <rel>]... [--depth N]

Read-only. Each hop is one line that reads along the path: `<from> --<rel>--> <to>` when the edge points forward,
`<from> <--<rel>-- <to>` when it points back. Then a blank line and `<key>: <title>` once per entry on the path.
Default `--depth 6` (1 to 10). `--rel` repeats and replaces the default rels (part_of, provides, requires,
conflicts_with); `--rel any` walks every edge. The search reads at most 200 entries; when it stops there it does not
claim that no path exists. A negative result names what it searched. A word that names one entry is resolved and said
on its own line before the path.
A refusal (`NOT DONE — <reason>`, exit 2): an unknown key or word, a bad argument, a depth outside 1 to 10.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))

import codescout  # noqa: E402
import promptgraph as pg  # noqa: E402

SPEC = [
    (("src",), {}),
    (("dst",), {}),
    (("--rel",), {"action": "append", "default": []}),
    (("--depth",), {"type": int, "default": 6}),
]


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    try:
        ns = pg.parse(args, SPEC)
        if not 1 <= ns.depth <= 10:
            raise pg.Refused(f"--depth must be 1 to 10, and {ns.depth} was given")
        rels = pg.rels_of(ns.rel)
        graph = pg.Graph()
        box = codescout.box.key()
        a = pg.resolve(ns.src, box, graph)
        b = pg.resolve(ns.dst, box, graph)
        if a != ns.src:
            print(f'path from {a} (matched "{ns.src}")')
        if b != ns.dst:
            print(f'path to {b} (matched "{ns.dst}")')
        hops, truncated = pg.shortest_path(graph, a, b, rels, ns.depth)
        if hops is None and truncated:
            print(f"no path found between {a} and {b} so far; {pg.budget_line()}")
        elif hops is None:
            print(f"no path between {a} and {b} within {ns.depth} hops (rels {pg.describe_rels(rels)}, both directions)")
        elif not hops:
            print(f"{a} is {b} (0 hops)")
        else:
            order = [a] + [edge.dst if way == "out" else edge.src for edge, way in hops]
            lines = [pg.hop_line(edge, way) for edge, way in hops]
            print("\n".join(lines + [""] + pg.title_lines(order, graph)))
        return 0
    except pg.Refused as e:
        print(f"{pg.REFUSAL}{e}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
