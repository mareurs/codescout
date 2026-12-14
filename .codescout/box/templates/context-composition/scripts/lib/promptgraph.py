"""Shared helpers of the context-composition verbs: read the graph from the derived index, resolve a word, render edges.

A verb reads the graph with depth-1 `doc.get(include_links=True)` calls, one per node, and caches each answer.
Nothing here writes: a verb that needs a write has no place in this collection.
"""
import argparse
import os
import re
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass

import codescout

REFUSAL = "NOT DONE — "
DEFAULT_RELS = ("part_of", "provides", "requires", "conflicts_with")
ENTRY_BUDGET = 200
PREFETCH_WORKERS = 8
CITES = "cites"
# What `doc.get` says when the id names no document: a key that no file holds, or a word that is no key at all.
NO_DOCUMENT_TEXTS = ("no committed or working-tree document", "which is not a document key")


class Refused(Exception):
    """A reason a verb cannot answer; the verb prints `REFUSAL + str(e)` and returns 2."""


class NoSuchKey(Refused):
    """The key names no document of this checkout."""


class Unreadable(Refused):
    """`doc.get` failed on the key for another reason: the key is shared, or it lies outside the key space."""


@dataclass(frozen=True)
class Edge:
    src: str
    rel: str
    dst: str

    def line(self):
        return f"{self.src} --{self.rel}--> {self.dst}"


@dataclass
class Node:
    key: str
    title: str
    kind: str
    status: str
    anchors: list
    out: list
    inc: list
    rel_path: str = ""


def _read(key):
    return codescout.doc.get(id=key, include_links=True, links_direction="both")


class Graph:
    """The nodes read so far. `reads` counts the `doc.get` calls, for the entry budget."""

    def __init__(self, get=None):
        self._get = get or _read
        self._nodes = {}
        self._missing = set()
        self._broken = {}
        self.reads = 0

    def node(self, key):
        if key in self._nodes:
            return self._nodes[key]
        if key in self._missing:
            raise NoSuchKey(f"no document has the key `{key}`")
        if key in self._broken:
            raise Unreadable(self._broken[key])
        self.reads += 1
        return self._take(key, *self._try(key))

    def _try(self, key):
        """One `doc.get`: `(answer, None)`, or `(None, error)` for a `CodescoutError`. Safe to run in a thread."""
        try:
            return self._get(key), None
        except codescout.CodescoutError as e:
            return None, e

    def _take(self, key, answer, error):
        """Record the outcome of one read of `key`, and return its node or raise the refusal."""
        if error is not None:
            if any(text in str(error) for text in NO_DOCUMENT_TEXTS):
                self._missing.add(key)
                raise NoSuchKey(f"no document has the key `{key}`") from error
            self._broken[key] = f"codescout failed on `{key}`: {error}"
            raise Unreadable(self._broken[key]) from error
        links = answer.get("links") or {}
        extra = answer.get("extra") or {}
        node = Node(
            key=key,
            title=str(answer.get("title") or ""),
            kind=str(extra.get("entry_kind") or ""),
            status=str(answer.get("status") or ""),
            anchors=list(extra.get("anchors") or []),
            out=[Edge(key, l.get("rel") or CITES, l["key"]) for l in links.get("outgoing") or [] if l.get("key")],
            inc=[Edge(l["key"], l.get("rel") or CITES, key) for l in links.get("incoming") or [] if l.get("key")],
            rel_path=str(answer.get("rel_path") or ""),
        )
        self._nodes[key] = node
        return node

    def prefetch(self, keys):
        """Read the keys not known yet, `PREFETCH_WORKERS` at a time, so that a later `node(key)` costs no read.

        Each read is one `codescout` subprocess (about 0.15 s), so a verb that will read every live entry calls this
        first. An answer is recorded as `node` records it, errors included, and a refusal waits in the cache for the
        `node` call that asks for that key. `reads` counts each key once.
        """
        todo = list(dict.fromkeys(k for k in keys if not self.known(k)))
        if len(todo) < 2:
            return
        with ThreadPoolExecutor(max_workers=PREFETCH_WORKERS) as pool:
            outcomes = list(pool.map(self._try, todo))
        for key, (answer, error) in zip(todo, outcomes):
            self.reads += 1
            try:
                self._take(key, answer, error)
            except Refused:
                pass

    def known(self, key):
        """Whether `key` was looked up already, whatever the answer was: a second look costs no read."""
        return key in self._nodes or key in self._missing or key in self._broken

    def edges(self, key, direction, rels):
        """The edges of `key` in `direction` (`out`, `in` or `both`), kept when their rel is in `rels` (`None`: any)."""
        node = self.node(key)
        found = []
        if direction in ("out", "both"):
            found += node.out
        if direction in ("in", "both"):
            found += node.inc
        seen, kept = set(), []
        for edge in found:
            if (rels is None or edge.rel in rels) and edge not in seen:
                seen.add(edge)
                kept.append(edge)
        return kept


def _project_args():
    root = os.environ.get("CODESCOUT_PROJECT")
    return ["--project", root] if root else []


def live_entries(box_key):
    """The entries of `box_key` whose status is `current`, as `box list --json` prints them."""
    try:
        answer = codescout.run("box", *_project_args(), box_key, "list", "--json")
    except codescout.CodescoutError as e:
        raise Refused(f"codescout failed: {e}") from e
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        raise Refused(f"`codescout box {box_key} list --json` returned no `entries` list")
    return [e for e in entries if e.get("status") == "current"]


def resolve(word, box_key, graph, kind=None):
    """The key that `word` names: an exact key, else the one live entry whose key or title holds `word`.

    The exact-key probe never refuses: a word that is another document's key, or that `doc.get` cannot read, goes on
    to the title search. With `kind`, an entry of another kind is skipped; when nothing else matches, the refusal
    says what the word named.
    """
    named = None
    try:
        found = graph.node(word)
        if not kind or found.kind == kind:
            return word
        named = f"`{word}` is {found.kind or 'no entry'}, not a {kind}"
    except Refused:
        pass
    needle = word.lower()
    hits = [
        e
        for e in live_entries(box_key)
        if (not kind or e.get("kind") == kind)
        and (needle in str(e.get("key", "")).lower() or needle in str(e.get("title", "")).lower())
    ]
    what = f"live {kind}" if kind else "live entry"
    if not hits:
        raise Refused(named or f"`{word}` is no key, and no {what} of {box_key} has it in its key or title")
    if len(hits) > 1:
        whole = [e for e in hits if str(e.get("title", "")).lower() == needle]
        if len(whole) == 1:
            return whole[0]["key"]
        shown = ", ".join(f"`{e['key']}`" for e in hits[:5])
        more = f" and {len(hits) - 5} more" if len(hits) > 5 else ""
        raise Refused(f"`{word}` matches {len(hits)} entries: {shown}{more}; give one key")
    return hits[0]["key"]


class _Parser(argparse.ArgumentParser):
    def error(self, message):
        raise Refused(message)


def parse(args, spec):
    """Parse `args`. `spec` is a list of `(names, kwargs)` pairs for `add_argument`; a bad argument raises `Refused`."""
    parser = _Parser(add_help=False, allow_abbrev=False)
    for names, kwargs in spec:
        parser.add_argument(*names, **kwargs)
    return parser.parse_args(args)


def rels_of(values):
    """The rels to walk: `None` for `any`, the values given, or the four default rels."""
    if "any" in values:
        return None
    return set(values) if values else set(DEFAULT_RELS)


def describe_rels(rels):
    return "any" if rels is None else ",".join(sorted(rels))


def none_found(start, direction, rels, depth):
    """The negative line: it names what was searched."""
    return f"no edges of {start} (direction {direction}, rels {describe_rels(rels)}, depth {depth})"


def title_lines(keys, graph):
    """`<key>: <title>` for each key, in order; an entry that cannot be read is named as such."""
    lines = []
    for key in keys:
        try:
            title = graph.node(key).title
        except NoSuchKey:
            title = "(not in the index)"
        except Unreadable as e:
            title = f"(cannot be read: {str(e)[:100]})"
        lines.append(f"{key}: {title}")
    return lines


def render(edges, graph):
    """The edge lines, a blank line, then `<key>: <title>` once per node in order of first appearance."""
    order = []
    for e in edges:
        for key in (e.src, e.dst):
            if key not in order:
                order.append(key)
    return [e.line() for e in edges] + [""] + title_lines(order, graph)


def budget_line():
    return f"stopped after reading {ENTRY_BUDGET} entries; narrow --rel or --depth"


def within_budget(graph, edges):
    """The leading `edges` whose two ends are read inside `ENTRY_BUDGET` reads, and whether some were left out.

    An end that cannot be read keeps its edge, as in `walk`; `title_lines` names it.
    """
    kept = []
    for edge in edges:
        for key in (edge.src, edge.dst):
            if graph.known(key):
                continue
            if graph.reads >= ENTRY_BUDGET:
                return kept, True
            try:
                graph.node(key)
            except Refused:
                pass
        kept.append(edge)
    return kept, False


def _other(edge, key):
    return edge.dst if edge.src == key else edge.src


def walk(graph, start, direction, rels, depth):
    """Breadth-first walk of up to `depth` hops from `start`.

    Returns `(edges, truncated)`: each edge once, in visit order. Every entry that an edge reaches is read when it
    is found, so its title is cached. An entry that cannot be read keeps its edge, is named by `title_lines`, and is
    not walked on. `truncated` is true when the walk stopped because `graph.reads` reached `ENTRY_BUDGET`; an edge
    whose far end could not be read for that reason is then left out.
    """
    graph.node(start)
    seen, seen_edges, edges = {start}, set(), []
    frontier = [start]
    for _ in range(depth):
        found = []
        for key in frontier:
            for edge in graph.edges(key, direction, rels):
                if edge in seen_edges:
                    continue
                far = _other(edge, key)
                if far not in seen:
                    if graph.reads >= ENTRY_BUDGET:
                        return edges, True
                    seen.add(far)
                    try:
                        graph.node(far)
                    except Refused:
                        pass
                    else:
                        found.append(far)
                seen_edges.add(edge)
                edges.append(edge)
        frontier = found
    return edges, False


def shortest_path(graph, a, b, rels, depth):
    """The shortest chain of edges from `a` to `b`, crossing edges in either direction.

    Returns `(hops, truncated)`. `hops` is a list of `(edge, "out" | "in")`, `"out"` when the edge was crossed from
    its `src`; `[]` when `a == b`; `None` when no chain of at most `depth` hops exists. An entry that cannot be read
    is not walked through. `truncated` is true when the search stopped at `ENTRY_BUDGET` reads, so a `None` then is
    not a proof that no chain exists.
    """
    if a == b:
        return [], False
    came = {a: None}
    frontier = [a]
    for _ in range(depth):
        found = []
        for key in frontier:
            if graph.reads >= ENTRY_BUDGET:
                return None, True
            try:
                around = graph.edges(key, "both", rels)
            except Refused:
                continue
            for edge in around:
                far = _other(edge, key)
                if far in came:
                    continue
                came[far] = (key, edge, "out" if edge.src == key else "in")
                if far == b:
                    hops = []
                    while came[far] is not None:
                        prev, hop_edge, way = came[far]
                        hops.append((hop_edge, way))
                        far = prev
                    return hops[::-1], False
                found.append(far)
        frontier = found
    return None, False


def hop_line(edge, way):
    """One hop of a path, written so that the line reads along the path."""
    if way == "out":
        return f"{edge.src} --{edge.rel}--> {edge.dst}"
    return f"{edge.dst} <--{edge.rel}-- {edge.src}"


class SegmentError(Exception):
    """A segment name that does not name exactly one segment of a text."""


class SegmentNotFound(SegmentError):
    pass


class SegmentAmbiguous(SegmentError):
    """The name is on several `@seg` lines; `lines` holds their 1-indexed numbers."""

    def __init__(self, lines):
        super().__init__(f"segment name on lines {lines}")
        self.lines = lines


_SURFACE_PREFIX = "<!-- @surface "
_SEG_PREFIX = "<!-- @seg "
_CLOSE_SUFFIX = " -->"
_END_MARKER = "<!-- @end -->"
# What Rust's `str::trim` removes: the Unicode `White_Space` property, and `\n`, which a line holds only at its end.
# Python's `str.strip` also removes `\x1c` to `\x1f`, which Rust keeps, so a line wrapped in one is no marker to Rust.
_RUST_WHITE_SPACE = (
    "\t\x0b\x0c\r \x85\xa0\u1680"
    + "".join(chr(c) for c in range(0x2000, 0x200B))
    + "\u2028\u2029\u202f\u205f\u3000\n"
)


def _trim(line):
    """`line` without the white space that Rust's `str::trim` removes at its two ends."""
    return line.strip(_RUST_WHITE_SPACE)


def _marker_body(trimmed, prefix):
    """The body between `prefix` and ` -->`; none when the line has another shape or its body holds `<!--`."""
    if not trimmed.startswith(prefix):
        return None
    rest = trimmed[len(prefix) :]
    if not rest.endswith(_CLOSE_SUFFIX):
        return None
    body = rest[: -len(_CLOSE_SUFFIX)]
    return None if "<!--" in body else body


def _classify(line):
    """`("end",)`, `("surface",)`, `("seg", name)` or `None`: port of `classify` in `src/markdown/prompt_markers.rs`."""
    trimmed = _trim(line)
    if trimmed == _END_MARKER:
        return ("end",)
    if _marker_body(trimmed, _SURFACE_PREFIX) is not None:
        return ("surface",)
    name = _marker_body(trimmed, _SEG_PREFIX)
    return None if name is None else ("seg", name)


def _scan(text):
    """Every `@seg` segment of `text`, in order, as `(name, line, text)`: port of `scan` in the same file."""
    lines = re.findall(r"[^\n]*\n|[^\n]+", text)
    found, open_at = [], None
    for idx, line in enumerate(lines):
        marker = _classify(line)
        if marker is None:
            continue
        if open_at is not None:
            at, start = open_at
            found[at][2] = "".join(lines[start:idx])
            open_at = None
        if marker[0] == "seg":
            found.append([marker[1], idx + 1, ""])
            open_at = (len(found) - 1, idx + 1)
    if open_at is not None:
        at, start = open_at
        found[at][2] = "".join(lines[start:])
    return found


def segment_text(text, name):
    """The text of the segment `name`: port of `segment_text` in `src/markdown/prompt_markers.rs`.

    Lines split on `\\n` only, each keeping its newline. Raises `SegmentNotFound`, or `SegmentAmbiguous` when the
    name is on several `@seg` lines.
    """
    hits = [s for s in _scan(text) if s[0] == name]
    if not hits:
        raise SegmentNotFound(name)
    if len(hits) > 1:
        raise SegmentAmbiguous([s[1] for s in hits])
    return hits[0][2]


def split_anchor(anchor):
    """`("path", "@seg")` for `path#@seg sha256:…`, `("path", "SYMBOL")` for a symbol, `("path", None)` for a file."""
    target = anchor.split(" sha256:")[0].strip()
    path, sep, fragment = target.partition("#")
    return path, (fragment if sep else None)


def drifted(box_key):
    """The keys of the entries of `box_key` whose anchor changed or is gone, as `box decisions --json` reports them.

    `box check --json` is not used: it exits 1 whenever the collection has any finding, which is when this is needed.
    `decisions --json` exits 0, reads no script, and gives each entry its `state` and its structured `reasons`.
    """
    try:
        answer = codescout.run("box", *_project_args(), box_key, "decisions", "--json")
    except codescout.CodescoutError as e:
        raise Refused(f"codescout failed: {e}") from e
    boxes = answer.get("boxes") if isinstance(answer, dict) else None
    if not isinstance(boxes, list):
        raise Refused(f"`codescout box {box_key} decisions --json` returned no `boxes` list")
    keys = set()
    for one in boxes:
        for entry in one.get("decisions") or []:
            if any(r.get("kind") in ("anchor_changed", "anchor_gone") for r in entry.get("reasons") or []):
                keys.add(entry["key"])
    return keys
