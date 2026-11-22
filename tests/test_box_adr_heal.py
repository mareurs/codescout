"""Tests for `heal.py` of the `adr` box: the one repair it writes and the one it only prints.

`heal.py` loads `check.py` beside it by path. A fake `codescout` module in `sys.modules` holds the
entries of the box in a dict and records every `doc.update`; its `box.close` and `run` raise, so a
test sees at once when `heal` closes, reaffirms or supersedes.
"""
import hashlib
import importlib.util
import json
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parents[1] / ".codescout" / "scripts" / "adr" / "heal.py"
ROOT = "/home/dev/checkout"
BOX_DIR = "docs/trackers/ledgers/adr"


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.docs = {}
        self.updates = []
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                if BOX_DIR not in json.dumps(filters):
                    raise AssertionError(f"unexpected find: {filters}")
                rows = [
                    {"id": "readme-id", "title": "adr", "status": "active",
                     "abs_path": f"{ROOT}/{BOX_DIR}/readme.md"}
                ]
                rows += [
                    {k: d[k] for k in ("id", "title", "status", "abs_path")} for d in fake.docs.values()
                ]
                return iter(rows)

            def get(self, **args):
                assert args.get("full") is True
                return fake.docs[args["id"]]

            def create(self, **args):
                raise AssertionError("heal must not create")

            def update(self, **args):
                fake.updates.append(args)
                fake.docs[args["id"]]["body"] = args["patch"]["body"]
                return {"ok": True}

        class Box:
            def key(self):
                return "adr"

            def dir(self):
                return BOX_DIR

            def close(self, *a, **k):
                raise AssertionError("heal must not close")

            def reaffirm(self, *a, **k):
                raise AssertionError("heal must not reaffirm")

            def supersede(self, *a, **k):
                raise AssertionError("heal must not supersede")

        def run(*a, **k):
            raise AssertionError("heal must not run a command")

        self.doc = Doc()
        self.box = Box()
        self.run = run


@pytest.fixture
def verb(monkeypatch):
    fake = FakeCodescout()
    monkeypatch.setitem(sys.modules, "codescout", fake)
    monkeypatch.setenv("CODESCOUT_PROJECT", ROOT)
    spec = importlib.util.spec_from_file_location("adr_heal_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.fake = fake
    module.files = {}
    module.tracked = []
    module.check.tracked_paths = lambda root: list(module.tracked)
    return module


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def doc(key, kind="decision", status="accepted", anchors=(), body="**Scope:** all of it.\n"):
    fields = {"entry_kind": kind}
    if anchors:
        fields["anchors"] = list(anchors)
    return {
        "id": f"id-{key}",
        "title": key,
        "status": status,
        "abs_path": f"{ROOT}/{BOX_DIR}/{key}.md",
        "extra": fields,
        "body": body,
    }


def plant(verb, *docs):
    for d in docs:
        verb.fake.docs[d["id"]] = d


def run(verb, argv=None, capsys=None):
    code = verb.main(argv, read=lambda path: verb.files.get(path))
    return code, capsys.readouterr().out


def superseded_pair(successors=("new",)):
    old = doc("old", status="superseded", body="**Scope:** x.\n")
    news = [doc(k, body=f"**Scope:** x.\n**Supersedes:** [[old]]\n") for k in successors]
    return old, news


def test_a_missing_successor_link_is_written_once(verb, capsys):
    old, news = superseded_pair()
    plant(verb, old, *news)
    code, out = run(verb, [], capsys)
    assert code == 0
    assert len(verb.fake.updates) == 1
    update = verb.fake.updates[0]
    assert update["id"] == "id-old"
    assert update["patch"]["body"].endswith("**Superseded by:** [[new]]\n")
    assert update["patch"]["body"].startswith("**Scope:** x.\n")
    assert "healed old: Superseded by [[new]]" in out
    code, out = run(verb, [], capsys)
    assert len(verb.fake.updates) == 1
    assert out.strip() == "nothing to heal"


def test_two_successors_write_nothing(verb, capsys):
    old, news = superseded_pair(("new-a", "new-b"))
    plant(verb, old, *news)
    code, out = run(verb, [], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert out.strip() == "nothing to heal"


def test_a_moved_anchor_prints_the_reaffirm_command_and_writes_nothing(verb, capsys):
    text = "fn a() {}\n"
    d = doc("pick", anchors=[f"old/a.rs sha256:{sha(text.rstrip())}", "src/keep.rs#f sha256:" + "0" * 64])
    plant(verb, d)
    verb.tracked = ["new/a.rs", "src/keep.rs"]
    verb.files = {f"{ROOT}/new/a.rs": text, f"{ROOT}/src/keep.rs": "x\n"}
    code, out = run(verb, [], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert out.startswith("not healed pick: anchor old/a.rs moved to new/a.rs;")
    assert "codescout box adr reaffirm pick --anchor new/a.rs --anchor src/keep.rs#f" in out
    assert "old/a.rs --anchor" not in out


def test_dry_run_writes_nothing(verb, capsys):
    old, news = superseded_pair()
    plant(verb, old, *news)
    code, out = run(verb, ["--dry-run"], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert out.startswith("would heal old: Superseded by [[new]]")


def test_a_changed_anchor_is_not_healed(verb, capsys):
    d = doc("pick", anchors=[f"src/a.rs sha256:{sha('old text')}"])
    plant(verb, d)
    verb.tracked = ["src/a.rs"]
    verb.files = {f"{ROOT}/src/a.rs": "new text\n"}
    code, out = run(verb, [], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert out.strip() == "nothing to heal"


def test_heal_never_closes_reaffirms_or_supersedes(verb, capsys):
    old, news = superseded_pair()
    text = "fn a() {}\n"
    moved = doc("pick", anchors=[f"old/a.rs sha256:{sha(text.rstrip())}"])
    plant(verb, old, *news, moved)
    verb.tracked = ["new/a.rs"]
    verb.files = {f"{ROOT}/new/a.rs": text}
    code, out = run(verb, [], capsys)
    assert code == 0
    assert len(verb.fake.updates) == 1
    assert "healed old" in out and "not healed pick" in out


def test_a_codescout_error_refuses_with_exit_2(verb, capsys):
    old, news = superseded_pair()
    plant(verb, old, *news)

    def boom(**args):
        raise verb.codescout.CodescoutError("door shut")

    verb.fake.doc.update = boom
    code, out = run(verb, [], capsys)
    assert code == 2
    assert out.startswith("NOT DONE — ")
