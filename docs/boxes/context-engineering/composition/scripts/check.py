"""Report the findings of the context-composition graph itself, one line each: `<key>: <what is wrong>`.

    codescout box <address> check

Read-only; the core runs it after its own check. Findings, exit 1: a live fragment whose anchor changed or is gone
(`<key>: drifted; re-read it and the surfaces it is part of: <surface key>, ...`); a feature that no live fragment
provides; a `requires` cycle (once, at the lowest key of the cycle); a `requires` or
`conflicts_with` line whose target is not a live fragment. Nothing printed and exit 0 when the graph is clean.
A refusal (`NOT DONE — <reason>`, exit 2): the verb was given an argument, or the core could not list the box.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))

import codescout  # noqa: E402
import promptgraph as pg  # noqa: E402

LABELS = {"requires": "requires", "conflicts_with": "conflicts with"}


def cycles_of(requires):
    """The `requires` cycles of `{key: [targets]}`, each rotated to start at its lowest key, each once."""
    found, color = [], {}

    def visit(key, stack):
        color[key] = "gray"
        stack.append(key)
        for target in requires.get(key, []):
            if color.get(target) == "gray":
                cycle = stack[stack.index(target) :]
                at = cycle.index(min(cycle))
                rotated = tuple(cycle[at:] + cycle[:at])
                if rotated not in found:
                    found.append(rotated)
            elif target not in color:
                visit(target, stack)
        stack.pop()
        color[key] = "black"

    for key in sorted(requires):
        if key not in color:
            visit(key, [])
    return found


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    if args:
        print(f"{pg.REFUSAL}check takes no arguments, and `{args[0]}` was given; usage: codescout box <key> check")
        return 2
    try:
        graph = pg.Graph()
        live = [e["key"] for e in pg.live_entries(codescout.box.key())]
        drifted = pg.drifted(codescout.box.key())
        graph.prefetch(live)
        findings, requires = [], {}
        for key in live:
            node = graph.node(key)
            if node.kind == "fragment":
                if key in drifted:
                    surfaces = sorted({e.dst for e in graph.edges(key, "out", {"part_of"})})
                    findings.append(f"{key}: drifted; re-read it" + (f" and the surfaces it is part of: {', '.join(surfaces)}" if surfaces else ""))
                for edge in node.out:
                    if edge.rel not in LABELS:
                        continue
                    try:
                        target = graph.node(edge.dst)
                    except pg.NoSuchKey:
                        findings.append(f"{key}: {LABELS[edge.rel]} {edge.dst}, which is no document")
                        continue
                    if target.kind != "fragment":
                        findings.append(
                            f"{key}: {LABELS[edge.rel]} {edge.dst}, which is {'a ' + target.kind if target.kind else 'no entry'}, not a fragment"
                        )
                    elif target.status != "current":
                        findings.append(f"{key}: {LABELS[edge.rel]} {edge.dst}, which is {target.status}, not a live fragment")
                    elif edge.rel == "requires":
                        requires.setdefault(key, []).append(edge.dst)
            elif node.kind == "feature":
                if not any(is_live_fragment(graph, e.src) for e in graph.edges(key, "in", {"provides"})):
                    findings.append(f"{key}: no live fragment provides it")
        for cycle in cycles_of(requires):
            findings.append(f"{cycle[0]}: requires cycle {' -> '.join(cycle + (cycle[0],))}")
        if findings:
            print("\n".join(sorted(findings)))
            return 1
        return 0
    except pg.Refused as e:
        print(f"{pg.REFUSAL}{e}")
        return 2


def is_live_fragment(graph, key):
    try:
        node = graph.node(key)
    except pg.NoSuchKey:
        return False
    return node.kind == "fragment" and node.status == "current"


if __name__ == "__main__":
    sys.exit(main())
