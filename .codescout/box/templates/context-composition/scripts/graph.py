"""Print the edges around one entry (a key or a word of its title), or the out-edges of every live entry.

    codescout box <address> graph [<key or word>] [--rel <rel>]...

Read-only. With a key: its edges in both directions, one per line as `<src> --<rel>--> <dst>`, a blank line, then
`<key>: <title>` once per entry. Without a key: the out-edges of every live entry of this collection, each once.
`--rel` repeats and replaces the default rels (part_of, provides, requires, conflicts_with); `--rel any` walks every edge.
The walk reads at most 200 entries and says so when it stops. A word that names one live entry is resolved and said on the first line. A negative result names what it searched.
A refusal (`NOT DONE — <reason>`, exit 2): an unknown key, a word that matches no entry or several, a bad argument, a failed `doc` call.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))

import codescout  # noqa: E402
import promptgraph as pg  # noqa: E402

SPEC = [
    (("key",), {"nargs": "?"}),
    (("--rel",), {"action": "append", "default": []}),
]


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    try:
        ns = pg.parse(args, SPEC)
        rels = pg.rels_of(ns.rel)
        graph = pg.Graph()
        box = codescout.box.key()
        if ns.key:
            key = pg.resolve(ns.key, box, graph)
            if key != ns.key:
                print(f'graph of {key} (matched "{ns.key}")')
            edges, truncated = pg.walk(graph, key, "both", rels, 1)
            if not edges:
                print(pg.none_found(key, "both", rels, 1))
                return 0
        else:
            edges, seen = [], set()
            live = pg.live_entries(box)
            visit = live[: pg.ENTRY_BUDGET]
            truncated = len(visit) < len(live)
            graph.prefetch([e["key"] for e in visit])
            for entry in visit:
                for edge in graph.edges(entry["key"], "out", rels):
                    if edge not in seen:
                        seen.add(edge)
                        edges.append(edge)
            edges, cut = pg.within_budget(graph, edges)
            truncated = truncated or cut
            if not edges:
                print(f"no edges among the live entries of {box} (rels {pg.describe_rels(rels)})")
                return 0
        print("\n".join(pg.render(edges, graph)))
        if truncated:
            print(pg.budget_line())
        return 0
    except pg.Refused as e:
        print(f"{pg.REFUSAL}{e}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
