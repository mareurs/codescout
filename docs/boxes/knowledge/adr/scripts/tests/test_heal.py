"""Tests for `heal.py` of the `adr` box: the one repair it writes and the one it only prints.

`heal.py` loads `check.py` beside it by path. A fake `codescout` module in `sys.modules` holds the
entries of the box in a dict and records every `doc.update`. Its `doc.create`, `box.close` and `run`
(but for the list of the entries) raise, and its `doc.update` refuses a patch with any key but `body`, so a test sees at once when `heal`
creates or closes an entry, changes more than a body, or runs a command (the only way to reaffirm or
supersede). The fixture replaces `check.read_text` and `check.tracked_paths` with lookups in the
module's `files` (absolute path to text) and `tracked` (relative paths).
"""
import hashlib
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "heal.py"
ROOT = "/home/dev/checkout"
BOX_DIR = "docs/boxes/knowledge/adr"


def list_row_of(d):
    """What `box list --all --json` returns for the entry `d`."""
    return {
        "key": d["key"],
        "path": d["rel_path"],
        "status": d["status"],
        "title": d["title"],
        "kind": d["extra"].get("entry_kind"),
        "anchors": d["extra"].get("anchors", []),
        "archived": False,
        "fields": {},
    }


def find_row_of(d):
    """What a project-scope `doc find` returns for `d`: an `id` only where the key cannot name the
    document alone."""
    row = {"key": d["key"], "kind": "entry", "rel_path": d["rel_path"], "status": d["status"], "title": d["title"]}
    if "id" in d:
        row["id"] = d["id"]
    return row


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.docs = {}
        self.updates = []
        self.entry_files = {}
        fake = self

        class Doc:
            def find_iter(self, *, page=200, include_archived=False, filter):
                path = filter["rel_path"]["contains"]
                hidden = () if include_archived else ("superseded",)  # as the real find does
                return iter([
                    find_row_of(d) for d in fake.docs.values() if path in d["rel_path"] and d["status"] not in hidden
                ])

            def get(self, **args):
                assert args.get("full") is True
                return fake.docs[args["id"]]

            def create(self, **args):
                raise AssertionError("heal must not create")

            def update(self, **args):
                # A status or extra in the patch would close or edit the entry: only the body is allowed.
                assert set(args["patch"]) == {"body"}, f"heal patched more than the body: {args['patch']}"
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

        def run(*a, **k):
            if a != ("box", "--project", ROOT, fake.box.key(), "list", "--all", "--json"):
                raise AssertionError(f"heal must not run a command: {a}")
            for d in fake.docs.values():
                fake.entry_files[f"{ROOT}/{d['rel_path']}"] = f"---\nstatus: {d['status']}\n---\n\n{d['body']}"
            return {"entries": [list_row_of(d) for d in fake.docs.values()]}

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
    module.check.read_text = lambda path: {**fake.entry_files, **module.files}.get(path)
    return module


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def doc(key, kind="decision", status="accepted", anchors=(), body="**Scope:** all of it.\n"):
    fields = {"entry_kind": kind}
    if anchors:
        fields["anchors"] = list(anchors)
    return {
        "key": key,
        "kind": "entry",
        "title": key,
        "status": status,
        "rel_path": f"{BOX_DIR}/{key}.md",
        "extra": fields,
        "body": body,
    }


def plant(verb, *docs):
    for d in docs:
        verb.fake.docs[d.get("id") or d["key"]] = d


def run(verb, argv=None, capsys=None):
    code = verb.main(argv)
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
    assert update["id"] == "old"
    assert update["patch"]["body"].endswith("**Superseded by:** [[new]]\n")
    assert update["patch"]["body"].startswith("**Scope:** x.\n")
    assert "healed old: Superseded by [[new]]" in out
    code, out = run(verb, [], capsys)
    assert len(verb.fake.updates) == 1
    assert out.strip() == "nothing to heal"

def test_the_update_names_the_document_by_its_id_when_it_has_one(verb, capsys):
    old, news = superseded_pair()
    old["id"] = "id-old"  # a key that two documents share cannot name the entry alone
    plant(verb, old, *news)
    code, _ = run(verb, [], capsys)
    assert code == 0
    assert [u["id"] for u in verb.fake.updates] == ["id-old"]


def test_a_body_that_doc_get_cut_is_not_healed(verb, capsys):
    old, news = superseded_pair()
    # `doc.get(full=True)` cuts a body at 500 lines; writing it back would drop the rest.
    old["overflow"] = {"shown_lines": 500, "total_lines": 1012}
    plant(verb, old, *news)
    code, out = run(verb, [], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert "not healed old: its body is longer than one read returns" in out




def test_two_successors_write_nothing(verb, capsys):
    old, news = superseded_pair(("new-a", "new-b"))
    plant(verb, old, *news)
    code, out = run(verb, [], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert out.strip() == "nothing to heal"


def test_a_moved_anchor_prints_the_reaffirm_command_and_writes_nothing(verb, capsys, monkeypatch):
    monkeypatch.setattr(verb.fake.box, "key", lambda: "review/adr")
    text = "fn a() {}\n"
    d = doc("pick", anchors=[f"old/a.rs sha256:{sha(text.rstrip())}", "src/keep.rs#f sha256:" + "0" * 64])
    plant(verb, d)
    verb.tracked = ["new/a.rs", "src/keep.rs"]
    verb.files = {f"{ROOT}/new/a.rs": text, f"{ROOT}/src/keep.rs": "x\n"}
    code, out = run(verb, [], capsys)
    assert code == 0
    assert verb.fake.updates == []
    assert out.startswith("not healed pick: anchor old/a.rs moved to new/a.rs;")
    assert "codescout box review/adr reaffirm pick --anchor new/a.rs --anchor 'src/keep.rs#f'" in out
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


def test_the_body_written_keeps_the_original_text_as_a_prefix(verb, capsys):
    old, news = superseded_pair()
    old["body"] = "**Scope:** x.\n\n## Decision\nWe pick Y.\n"
    original = old["body"]
    plant(verb, old, *news)
    run(verb, [], capsys)
    assert verb.fake.updates[0]["patch"]["body"].startswith(original)


def moved_entry(verb, paths=("a", "b"), extra=()):
    texts = {p: f"fn {p}() {{}}\n" for p in paths}
    anchors = [f"old/{p}.rs sha256:{sha(texts[p].rstrip())}" for p in paths] + list(extra)
    plant(verb, doc("pick", anchors=anchors))
    verb.tracked = [f"new/{p}.rs" for p in paths]
    verb.files = {f"{ROOT}/new/{p}.rs": texts[p] for p in paths}


def test_two_moved_anchors_give_one_command_naming_both_new_paths(verb, capsys):
    moved_entry(verb)
    code, out = run(verb, [], capsys)
    assert code == 0 and verb.fake.updates == []
    commands = [l for l in out.splitlines() if "codescout box adr reaffirm" in l]
    assert len(commands) == 1
    assert commands[0].endswith("reaffirm pick --anchor new/a.rs --anchor new/b.rs")
    assert "--anchor old/" not in out


def test_a_moved_and_a_by_hand_anchor_give_no_command(verb, capsys):
    moved_entry(verb, paths=("a",), extra=["gone/x.rs#f sha256:" + "0" * 64])
    code, out = run(verb, [], capsys)
    assert code == 0 and verb.fake.updates == []
    assert out.startswith("not healed pick:")
    assert "reaffirm pick" not in out
    assert "re-anchor gone/x.rs#f by hand" in out


def test_a_hash_matching_two_files_is_by_hand_and_not_healed(verb, capsys):
    text = "fn a() {}\n"
    plant(verb, doc("pick", anchors=[f"old/a.rs sha256:{sha(text.rstrip())}"]))
    verb.tracked = ["x/a.rs", "y/a.rs"]
    verb.files = {f"{ROOT}/x/a.rs": text, f"{ROOT}/y/a.rs": text}
    code, out = run(verb, [], capsys)
    assert code == 0 and verb.fake.updates == []
    assert "reaffirm pick" not in out
    assert out.startswith("not healed pick:") and "re-anchor old/a.rs by hand" in out


def test_the_printed_command_quotes_the_key_and_targets(verb, capsys):
    text = "fn a() {}\n"
    plant(verb, doc("pick it", anchors=[f"old/a b.rs sha256:{sha(text.rstrip())}"]))
    verb.tracked = ["new/a b.rs"]
    verb.files = {f"{ROOT}/new/a b.rs": text}
    code, out = run(verb, [], capsys)
    assert out.startswith("not healed pick it: anchor old/a b.rs moved to new/a b.rs;")
    assert out.rstrip().endswith("codescout box adr reaffirm 'pick it' --anchor 'new/a b.rs'")


def test_an_unknown_argument_refuses_with_exit_2(verb, capsys):
    code, out = run(verb, ["--bogus"], capsys)
    assert code == 2
    assert out.startswith("NOT DONE — ")
