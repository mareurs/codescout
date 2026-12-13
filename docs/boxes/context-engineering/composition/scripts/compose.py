"""Print the fragments that give the asked features, closed under Requires, each with its anchor and its text.

    codescout box <address> compose <feature key or word>...

Read-only. For each feature it takes the live fragments that provide it and chooses the one that is part of the
most surfaces (then the shorter segment text, then the lower key), and names the others on the same line:
`<feature>: <fragment> (also: <fragment>, ...)`. It adds every fragment reachable by `requires`, then prints one
block per fragment, a required fragment before the one that needs it: `== <key> — <anchor target>`, then the text
that the anchor holds. A segment anchor (`path.md#@seg`) prints the segment text, and so does the anchor of a text
file (a path `*/files/<key>/<name>.md` with no `#` fragment) which prints the bytes of that file; any other anchor
prints the call that reads it. The first line is `compose: <n> features -> <m> fragments`.
Findings, exit 1: a feature that no live fragment provides (`missing: ...`; the rest still composes), a fragment
whose anchor changed (`DRIFTED — re-read and reaffirm`; still printed), a segment that is gone (`segment not found`, or `file not readable` for a text file),
a `requires` that names no live fragment. A `requires` cycle or a `conflicts_with` pair among the chosen fragments
is printed and nothing is composed.
A refusal (`NOT DONE — <reason>`, exit 2): no feature given, an unknown key, a word that is no feature or that
matches several.
"""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))

import codescout  # noqa: E402
import promptgraph as pg  # noqa: E402

SPEC = [(("features",), {"nargs": "+"})]
DRIFT_MARK = "  DRIFTED — re-read and reaffirm"
TEXT_FILE = re.compile(r"(?:^|/)files/[^/]+/[^/]+\.md$")


def _read(path):
    root = os.environ.get("CODESCOUT_PROJECT", ".")
    with open(os.path.join(root, path), encoding="utf-8", newline="") as f:
        return f.read()


def body_of(anchor):
    """`(target, body, bad)` of an anchor: the text it holds or the call that reads it; `bad` for a finding."""
    path, fragment = pg.split_anchor(anchor)
    if fragment is None:
        if not TEXT_FILE.search(path):
            return path, f'read it with read_file(path="{path}")', False
        try:
            return path, _read(path), False
        except OSError as e:
            return path, f"file not readable: {e}", True
    target = f"{path}#{fragment}"
    if not fragment.startswith("@"):
        if path.endswith(".md"):
            return target, f'read it with read_file(path="{path}", heading="{fragment}")', False
        return target, f'read it with symbols(name="{fragment}", path="{path}", include_body=true)', False
    try:
        text = _read(path)
    except OSError as e:
        return target, f"file not readable: {e}", True
    try:
        return target, pg.segment_text(text, fragment[1:]), False
    except pg.SegmentNotFound:
        return target, "segment not found", True
    except pg.SegmentAmbiguous as e:
        return target, f"segment name is on lines {e.lines}; it must name one segment", True


def text_length(node):
    """The length of the segment text or text file of `node`; a fragment with neither counts as the longest."""
    if not node.anchors:
        return float("inf")
    path, fragment = pg.split_anchor(node.anchors[0])
    is_segment = fragment is not None and fragment.startswith("@")
    is_text_file = fragment is None and TEXT_FILE.search(path) is not None
    if not (is_segment or is_text_file):
        return float("inf")
    _, body, bad = body_of(node.anchors[0])
    return float("inf") if bad else len(body)


def providers(graph, feature):
    live = []
    for edge in graph.edges(feature, "in", {"provides"}):
        try:
            node = graph.node(edge.src)
        except pg.NoSuchKey:
            continue
        if node.kind == "fragment" and node.status == "current":
            live.append(node)
    return sorted(live, key=lambda n: (-len({e.dst for e in n.out if e.rel == "part_of"}), text_length(n), n.key))


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    try:
        ns = pg.parse(args, SPEC)
        box = codescout.box.key()
        graph = pg.Graph()
        asked = []
        for word in ns.features:
            key = pg.resolve(word, box, graph, kind="feature")
            if key not in asked:
                asked.append(key)

        chosen, missing = {}, []
        for feature in asked:
            ranked = providers(graph, feature)
            if ranked:
                chosen[feature] = (ranked[0].key, [n.key for n in ranked[1:]])
            else:
                missing.append(feature)

        order, done, pulled, cycles, problems = [], set(), {}, [], []

        def visit(key, stack, feature):
            if feature not in pulled.setdefault(key, []):
                pulled[key].append(feature)
            if key in stack:
                cycle = " -> ".join(stack[stack.index(key) :] + [key])
                if cycle not in cycles:
                    cycles.append(cycle)
                return
            if key in done:
                return
            stack.append(key)
            for edge in graph.edges(key, "out", {"requires"}):
                try:
                    target = graph.node(edge.dst)
                except pg.NoSuchKey:
                    target = None
                if target is None or target.kind != "fragment" or target.status != "current":
                    problem = f"{key} requires {edge.dst}, which is not a live fragment"
                    if problem not in problems:
                        problems.append(problem)
                    continue
                visit(edge.dst, stack, feature)
            stack.pop()
            done.add(key)
            order.append(key)

        for feature, (fragment, _) in chosen.items():
            visit(fragment, [], feature)

        conflicts, members = [], set(order)
        for key in order:
            for edge in graph.edges(key, "both", {"conflicts_with"}):
                other = edge.dst if edge.src == key else edge.src
                pair = tuple(sorted((key, other)))
                if other in members and pair not in [c[0] for c in conflicts]:
                    a, b = pair
                    conflicts.append((pair, f"conflict: {a} conflicts with {b} ({a} for {', '.join(pulled[a])}; {b} for {', '.join(pulled[b])})"))

        findings = [f"missing: no live fragment provides {f}" for f in missing]
        findings += problems
        findings += [f"requires cycle: {c}" for c in cycles]
        findings += [text for _, text in conflicts]
        if cycles or conflicts:
            print("\n".join(findings))
            return 1

        lines = [f"compose: {len(chosen)} features -> {len(order)} fragments"]
        for feature in asked:
            if feature in chosen:
                fragment, others = chosen[feature]
                lines.append(f"{feature}: {fragment}" + (f" (also: {', '.join(others)})" if others else ""))
        lines += findings
        marked = pg.drifted(box) if order else set()
        bad_any = bool(findings)
        out = ["\n".join(lines) + "\n\n"]
        for key in order:
            node = graph.node(key)
            if node.anchors:
                target, text, bad = body_of(node.anchors[0])
            else:
                target, text, bad = "(no anchor)", "no anchor: add one with `--anchor`", True
            drift = key in marked
            bad_any = bad_any or bad or drift
            out.append(f"== {key} — {target}{DRIFT_MARK if drift else ''}\n{text}" + ("" if text.endswith("\n") else "\n") + "\n")
        sys.stdout.write("".join(out))
        return 1 if bad_any else 0
    except pg.Refused as e:
        print(f"{pg.REFUSAL}{e}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
