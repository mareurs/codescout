"""Shared fake of the `codescout` module for the tests of the context-composition verbs.

The fixture `fake` installs a `codescout` module in `sys.modules`. Its `doc.get` answers from the nodes that a test
adds, in the shape of a real `doc.get(include_links=True, links_direction="both")` answer. Its `run` answers from the
lists that a test sets. The module has no write method, so a verb that writes anything fails with an `AttributeError`.
A test calls `fake.add(...)`, `fake.list_entries(...)` and `fake.load("<verb>")`.
"""
import importlib.util
import sys
import threading
import time
import types
from pathlib import Path

import pytest

SCRIPTS = Path(__file__).resolve().parent.parent
BOX = "context-engineering/composition"


class CodescoutError(Exception):
    pass


class FakeDoc:
    def __init__(self, owner):
        self.owner = owner
        self.delay = 0.0
        self.inflight = 0
        self.max_inflight = 0
        self._lock = threading.Lock()

    def get(self, **kw):
        with self._lock:
            self.owner.gets.append(kw)
            self.inflight += 1
            self.max_inflight = max(self.max_inflight, self.inflight)
        try:
            if self.delay:
                time.sleep(self.delay)
            key = kw["id"]
            if key in self.owner.broken:
                raise CodescoutError(self.owner.broken[key])
            if " " in key:
                raise CodescoutError(f'`id` is "{key}", which is not a document key. doc(action="find") lists the keys')
            if key not in self.owner.nodes:
                raise CodescoutError(f"`id`: no committed or working-tree document of this checkout has the key `{key}`")
            return self.owner.nodes[key]
        finally:
            with self._lock:
                self.inflight -= 1


class FakeBox:
    def key(self):
        return BOX


class FakeCodescout(types.ModuleType):
    CodescoutError = CodescoutError

    def __init__(self, monkeypatch):
        super().__init__("codescout")
        self.monkeypatch = monkeypatch
        self.nodes = {}
        # `box check --json` exits 1 whenever it has a finding, and `codescout.run` raises on a non-zero exit, so a
        # verb that calls it is not served here; `decisions --json` exits 0 and carries the drift as data.
        self.lists = {("box", BOX, "decisions", "--json"): {"boxes": [{"key": "context-engineering-composition", "decisions": []}]}}
        self.broken = {}
        self.gets = []
        self.runs = []
        self.doc = FakeDoc(self)
        self.box = FakeBox()

    def add(self, key, title, kind="fragment", out=(), inc=(), status="current", anchors=()):
        """Add a node. `out` is a list of (rel, dst) pairs, `inc` a list of (rel, src) pairs."""
        self.nodes[key] = {
            "key": key,
            "title": title,
            "status": status,
            "rel_path": f"docs/boxes/context-engineering/composition/{key}.md",
            "links": {
                "outgoing": [{"key": d, "rel_path": f"{d}.md", "rel": r, "kind": "entry", "line": 1} for r, d in out],
                "incoming": [{"key": s, "rel_path": f"{s}.md", "rel": r, "kind": "entry", "line": 1} for r, s in inc],
            },
            "extra": {"entry_kind": kind, "anchors": list(anchors)},
        }
        return key

    def link(self, src, rel, dst):
        """Add the edge `src --rel--> dst` to both nodes, making a node of each end that does not exist yet."""
        for key in (src, dst):
            if key not in self.nodes:
                self.add(key, f"Title of {key}")
        item = {"rel_path": "x.md", "rel": rel, "kind": "entry", "line": 1}
        self.nodes[src]["links"]["outgoing"].append({"key": dst, **item})
        self.nodes[dst]["links"]["incoming"].append({"key": src, **item})

    def link_to_missing(self, src, rel, dst):
        """Add the edge `src --rel--> dst` where `dst` has no node: `doc.get` of `dst` raises a not-found error."""
        self.nodes[src]["links"]["outgoing"].append({"key": dst, "rel_path": "x.md", "rel": rel, "kind": "entry", "line": 1})

    def drift(self, key, kind="anchor_changed"):
        """Mark the entry `key` as suspect in the answer of `box decisions --json`, with one reason of `kind`."""
        answer = self.lists[("box", BOX, "decisions", "--json")]
        answer["boxes"][0]["decisions"].append(
            {"key": key, "kind": "fragment", "state": "suspect", "reasons": [{"kind": kind, "target": "x", "text": "anchor x"}]}
        )

    def list_entries(self, *keys, dropped=()):
        """Set the answer of `box list --json`: the nodes `keys` as live entries, `dropped` as dropped ones."""
        entries = [{"key": k, "kind": self.nodes[k]["extra"]["entry_kind"], "status": "current",
                    "title": self.nodes[k]["title"], "path": self.nodes[k]["rel_path"]} for k in keys]
        entries += [{"key": k, "kind": "fragment", "status": "dropped", "title": k, "path": f"{k}.md"} for k in dropped]
        self.lists[("box", BOX, "list", "--json")] = {"entries": entries}

    def run(self, *argv):
        argv = list(argv)
        if "--project" in argv:
            at = argv.index("--project")
            del argv[at : at + 2]
        self.runs.append(tuple(argv))
        if tuple(argv) not in self.lists:
            raise CodescoutError(f"unexpected call {argv}")
        return self.lists[tuple(argv)]

    def load(self, name):
        """Load `scripts/<name>.py` by path, with a fresh `promptgraph` bound to this fake."""
        self.monkeypatch.delitem(sys.modules, "promptgraph", raising=False)
        spec = importlib.util.spec_from_file_location(f"pe_{name}", SCRIPTS / f"{name}.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module


@pytest.fixture
def fake(monkeypatch):
    module = FakeCodescout(monkeypatch)
    monkeypatch.setitem(sys.modules, "codescout", module)
    monkeypatch.delenv("CODESCOUT_PROJECT", raising=False)
    return module
