"""Tests for `check.py` of the `adr` box: the defects of the decisions collection.

The script is loaded by path, with a fake `codescout` module in `sys.modules` that holds the entries
of the box in a dict, as `frictions/tests/test_check.py` does. `findings` gets a `read` function over
a dict of absolute path to text, so no test touches the real checkout.
"""
import hashlib
import importlib.util
import json
import struct
import sys
import time
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "check.py"
ROOT = "/home/dev/checkout"
BOX_DIR = "docs/boxes/knowledge/adr"


def row_of(d):
    """What a project-scope `doc find` returns for the document `d`: a key, a kind, a path relative to
    the checkout, a status, a title and a time. No `id` and no `abs_path` (the derived read)."""
    row = {
        "key": d["key"],
        "kind": d.get("kind", "entry"),
        "rel_path": d["rel_path"],
        "status": d["status"],
        "title": d["title"],
        "updated_at": 1,
    }
    if "id" in d:  # the derived read gives an `id` only where the key cannot name the document alone
        row["id"] = d["id"]
    return row


README = {
    "key": "adr",
    "kind": "collection",
    "rel_path": f"{BOX_DIR}/readme.md",
    "status": "active",
    "title": "adr",
}



class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.docs = {}
        self.gets = []
        self.ambiguous = set()
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                if BOX_DIR not in json.dumps(filters):
                    raise AssertionError(f"unexpected find: {filters}")
                rows = [row_of(README)] + [row_of(d) for d in fake.docs.values()]
                return iter(rows)

            def get(self, **args):
                if args["id"] == "adr":
                    raise AssertionError("the readme is not an entry")
                assert args.get("full") is True
                fake.gets.append(args)
                if args["id"] in fake.ambiguous:
                    raise fake.CodescoutError(f"the key {args['id']} does not name one document")
                return fake.docs[args["id"]]

            def create(self, **args):
                raise AssertionError("check must not write")

            def update(self, **args):
                raise AssertionError("check must not write")

        class Box:
            def key(self):
                return "adr"

            def dir(self):
                return BOX_DIR

        self.doc = Doc()
        self.box = Box()


@pytest.fixture
def verb(monkeypatch):
    fake = FakeCodescout()
    monkeypatch.setitem(sys.modules, "codescout", fake)
    monkeypatch.setenv("CODESCOUT_PROJECT", ROOT)
    spec = importlib.util.spec_from_file_location("adr_check_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.fake = fake
    return module


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def doc(key, kind="decision", status="accepted", anchors=(), body="**Scope:** all of it.\n", **extra):
    fields = {"entry_kind": kind, "anchors": list(anchors), **extra}
    if not fields["anchors"]:
        del fields["anchors"]
    return {
        "key": key,
        "kind": "entry",
        "title": key,
        "status": status,
        "rel_path": f"{BOX_DIR}/{key}.md",
        "extra": fields,
        "body": body,
    }


def anchor(target, text="one\n"):
    return f"{target} sha256:{sha(text.rstrip())}"


def reader(files):
    return lambda path: files.get(path)


def run(verb, docs, files=None, tracked=None):
    files = files or {}
    tracked = list(files) if tracked is None else tracked
    tracked = [p.removeprefix(ROOT + "/") for p in tracked]
    mapped = {f"{ROOT}/{p}" if not p.startswith("/") else p: t for p, t in files.items()}
    return verb.findings(ROOT, docs, tracked, reader(mapped))


def codes(found):
    return [f.code for f in found]


# -- hashing and the index -------------------------------------------------------------------


def test_normalised_hash_matches_the_core_rule(verb):
    assert verb.normalised_hash("a  \r\nb\r\n\r\n") == hashlib.sha256(b"a\nb").hexdigest()
    assert verb.normalised_hash("x\ry") == hashlib.sha256(b"x\ny").hexdigest()


def test_parse_anchor_splits_at_the_last_hash_mark(verb):
    h = "a" * 64
    assert verb.parse_anchor(f"src/a b.rs#f sha256:{h}") == ("src/a b.rs#f", h)


def build_index(version, entries, extensions=b""):
    """`entries` is a list of (path, extended) pairs; `extensions` goes before the checksum."""
    out = b"DIRC" + struct.pack(">II", version, len(entries))
    for path, extended in entries:
        raw = path.encode()
        flags = min(len(raw), 0xFFF) | (0x4000 if extended else 0)
        entry = bytes(40) + bytes(20) + struct.pack(">H", flags)
        if extended:
            entry += b"\0\0"
        entry += raw
        entry += b"\0" * (((len(entry) + 8) & ~7) - len(entry))
        out += entry
    return out + extensions + bytes(20)


def write_index(git_dir, data):
    git_dir.mkdir(parents=True, exist_ok=True)
    (git_dir / "index").write_bytes(data)


def test_tracked_paths_reads_a_version_2_index(verb, tmp_path):
    write_index(tmp_path / ".git", build_index(2, [("a.txt", False), ("dir/long-name.rs", False)]))
    assert verb.tracked_paths(str(tmp_path)) == ["a.txt", "dir/long-name.rs"]


def test_tracked_paths_reads_a_version_3_index(verb, tmp_path):
    write_index(tmp_path / ".git", build_index(3, [("a.txt", True), ("dir/b.rs", False)]))
    assert verb.tracked_paths(str(tmp_path)) == ["a.txt", "dir/b.rs"]


def test_tracked_paths_follows_a_gitdir_file(verb, tmp_path):
    real = tmp_path / "elsewhere" / "wt"
    write_index(real, build_index(2, [("x.md", False)]))
    work = tmp_path / "work"
    work.mkdir()
    (work / ".git").write_text(f"gitdir: {real}\n", encoding="utf-8")
    assert verb.tracked_paths(str(work)) == ["x.md"]


def test_tracked_paths_refuses_version_4(verb, tmp_path):
    write_index(tmp_path / ".git", build_index(4, [("a.txt", False)]))
    with pytest.raises(verb.Refusal, match="version 4"):
        verb.tracked_paths(str(tmp_path))


def test_tracked_paths_refuses_a_bad_signature(verb, tmp_path):
    write_index(tmp_path / ".git", b"NOPE" + bytes(40))
    with pytest.raises(verb.Refusal, match="signature"):
        verb.tracked_paths(str(tmp_path))


# -- the clean box and main ------------------------------------------------------------------


def test_a_clean_box_has_no_findings(verb):
    files = {"src/small.rs": "one\n"}
    docs = [
        doc("2026-11-01-a", anchors=[anchor("src/small.rs")]),
        doc("2026-11-02-p", kind="proposal", status="proposed", revisit_by="2027-01-01"),
    ]
    assert run(verb, docs, files) == []


def test_an_empty_box_exits_0_silently(verb, tmp_path, monkeypatch, capsys):
    write_index(tmp_path / ".git", build_index(2, []))
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    assert verb.main([]) == 0
    assert capsys.readouterr().out == ""


def test_main_prints_codes_and_exits_1(verb, tmp_path, monkeypatch, capsys):
    write_index(tmp_path / ".git", build_index(2, [("src/s.rs", False)]))
    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "s.rs").write_text("one\n", encoding="utf-8")
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    for key in ("2026-11-01-a", "2026-11-01-b"):
        d = doc(key, anchors=[anchor("src/s.rs")], body="no scope\n")
        verb.fake.docs[key] = d
    assert verb.main([]) == 1
    lines = capsys.readouterr().out.splitlines()
    assert sum(1 for line in lines if line.startswith("F5 2026-11-01-")) == 2
    assert sum(1 for line in lines if line.startswith("note: F10 ")) == 1

def test_main_points_a_moved_anchor_to_the_collection_heal_command(verb, tmp_path, monkeypatch, capsys):
    path = tmp_path / "new" / "moved.rs"
    path.parent.mkdir()
    content = "fn moved() {}\n"
    path.write_text(content, encoding="utf-8")
    write_index(tmp_path / ".git", build_index(2, [("new/moved.rs", False)]))
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    monkeypatch.setattr(verb.fake.box, "key", lambda: "review/adr")
    key = "2026-11-01-move"
    verb.fake.docs[key] = doc(key, anchors=[f"old/moved.rs sha256:{sha(content.rstrip())}"])

    assert verb.main([]) == 1
    line = next(line for line in capsys.readouterr().out.splitlines() if line.startswith("F6 "))
    assert "moved to new/moved.rs" in line
    assert "codescout box review/adr heal --dry-run" in line


def test_a_note_alone_exits_0(verb, tmp_path, monkeypatch, capsys):
    write_index(tmp_path / ".git", build_index(2, [("src/s.rs", False)]))
    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "s.rs").write_text("one\n", encoding="utf-8")
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    for key in ("2026-11-01-a", "2026-11-01-b"):
        d = doc(key, anchors=[anchor("src/s.rs")])
        verb.fake.docs[key] = d
    assert verb.main([]) == 0
    out = capsys.readouterr().out
    assert out.startswith("note: F10 ") and len(out.splitlines()) == 1


def test_a_refusal_prints_not_done_and_exits_2(verb, tmp_path, monkeypatch, capsys):
    write_index(tmp_path / ".git", build_index(4, []))
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    assert verb.main([]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


# -- the findings, one each ------------------------------------------------------------------


@pytest.mark.parametrize(
    "kind,status",
    [("decision", "proposed"), ("decision", "adopted"), ("proposal", "accepted"),
     ("proposal", "superseded")],
)
def test_f1_a_status_that_does_not_fit_the_kind(verb, kind, status):
    found = run(verb, [doc("2026-11-01-a", kind=kind, status=status, revisit_by="2027-01-01",
                           anchors=[], body="**Scope:** x\n**Unanchored:** y\n**Superseded by:** [[z]]\n")])
    assert codes(found) == ["F1"]
    assert found[0].entry == "2026-11-01-a"


def test_f2_an_accepted_decision_with_no_anchor_is_decided_not_built(verb):
    found = run(verb, [doc("2026-11-01-a")])
    assert codes(found) == ["F2"]
    assert "not built" in found[0].text


def test_f2_an_unanchored_line_exempts_the_decision(verb):
    body = "**Scope:** x\n\n**Unanchored:** a decision not to build\n"
    assert run(verb, [doc("2026-11-01-a", body=body)]) == []


def test_f3_a_whole_file_anchor_on_a_big_file(verb):
    big = "line\n" * 501
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/big.rs", big)])], {"src/big.rs": big})
    assert codes(found) == ["F3"]
    assert "src/big.rs" in found[0].text and "501" in found[0].text


def test_f3_a_symbol_anchor_on_a_big_file_is_fine(verb):
    big = "line\n" * 501
    docs = [doc("2026-11-01-a", anchors=[anchor("src/big.rs#f", "x")])]
    assert run(verb, docs, {"src/big.rs": big}) == []


def test_f3_the_readme_sets_the_limit(verb):
    text = "line\n" * 11
    files = {f"{BOX_DIR}/readme.md": "Anchor line limit: 10.\n", "src/m.rs": text}
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/m.rs", text)])], files)
    assert codes(found) == ["F3"]


def test_f3_a_whole_file_anchor_on_a_file_over_2_mb(verb, tmp_path):
    # `read_text` gives None for a file over 2 MB; that must not read as zero lines.
    huge = tmp_path / "src" / "huge.rs"
    huge.parent.mkdir()
    with open(huge, "wb") as handle:
        handle.truncate(verb.MAX_BYTES + 1)
    docs = [doc("2026-11-01-a", anchors=[f"src/huge.rs sha256:{'0' * 64}"])]
    found = verb.findings(str(tmp_path), docs, ["src/huge.rs"], verb.read_text)
    assert codes(found) == ["F3"]
    assert "src/huge.rs" in found[0].text and "over 2 MB" in found[0].text
    # A file of the limit's size or less, and one that is not there, are not this finding.
    small = tmp_path / "src" / "small.rs"
    small.write_text("line\n" * 10)
    docs = [doc("2026-11-01-b", anchors=[anchor("src/small.rs", "line\n" * 10)])]
    assert "F3" not in codes(verb.findings(str(tmp_path), docs, ["src/small.rs"], verb.read_text))



def test_f3_the_limit_is_read_from_the_template_when_the_box_readme_has_none(verb):
    # A box inherits the template's sections, so its own readme may not hold the line.
    text = "line\n" * 11
    files = {
        f"{BOX_DIR}/readme.md": "# adr\n",
        ".codescout/box/templates/adr/readme.md": "Anchor line limit: 10.\n",
        "src/m.rs": text,
    }
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/m.rs", text)])], files)
    assert codes(found) == ["F3"]


def test_line_limit_defaults_to_500(verb):
    assert verb.line_limit("nothing here") == 500
    assert verb.line_limit("x\nAnchor line limit: 80.\n") == 80


def test_f4_a_proposal_with_no_revisit_by(verb):
    found = run(verb, [doc("2026-11-01-p", kind="proposal", status="proposed")])
    assert codes(found) == ["F4"]


def test_f4_a_passed_date_is_not_repeated_here(verb):
    docs = [doc("2026-11-01-p", kind="proposal", status="proposed", revisit_by="2020-01-01")]
    assert run(verb, docs) == []


def test_f5_a_decision_in_force_with_no_scope(verb):
    found = run(verb, [doc("2026-11-01-a", body="**Unanchored:** x\n")])
    assert codes(found) == ["F5"]


def test_f6_one_file_of_that_name_with_the_hash_is_a_move(verb):
    text = "alpha\n"
    files = {"src/new/lib.rs": text, "src/other/lib.rs": "different\n"}
    d = doc("2026-11-01-a", anchors=[anchor("src/old/lib.rs", text)])
    found = run(verb, [d], files)
    assert codes(found) == ["F6"]
    assert "moved to src/new/lib.rs" in found[0].text


def test_f6_two_files_with_the_hash_are_by_hand(verb):
    text = "alpha\n"
    files = {"src/a/lib.rs": text, "src/b/lib.rs": text}
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/old/lib.rs", text)])], files)
    assert codes(found) == ["F6"]
    assert "re-anchor by hand" in found[0].text and "moved to" not in found[0].text


def test_f6_a_symbol_anchor_in_a_moved_file_is_never_matched_by_hash(verb):
    text = "alpha\n"
    files = {"src/new/lib.rs": text}
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/old/lib.rs#thing", text)])], files)
    assert codes(found) == ["F6"]
    assert "re-anchor by hand" in found[0].text and "moved to" not in found[0].text


def test_f7_a_superseded_entry_with_one_successor_gets_a_repair(verb):
    old = doc("2026-11-01-old", status="superseded")
    new = doc("2026-11-05-new", anchors=[anchor("src/s.rs")],
              body="**Scope:** x\n\n**Supersedes:** [[2026-11-01-old]]\n")
    found = run(verb, [old, new], {"src/s.rs": "one\n"})
    assert codes(found) == ["F7"]
    assert found[0].entry == "2026-11-01-old"
    assert found[0].repair == {"successor": "2026-11-05-new"}


def test_f7_two_successors_leave_the_repair_to_a_person(verb):
    old = doc("2026-11-01-old", status="superseded")
    one = doc("2026-11-05-one", anchors=[anchor("src/s.rs")],
              body="**Scope:** x\n**Supersedes:** [[2026-11-01-old]]\n")
    two = doc("2026-11-06-two", anchors=[anchor("src/t.rs")],
              body="**Scope:** x\n**Supersedes:** [[2026-11-01-old]]\n")
    found = run(verb, [old, one, two], {"src/s.rs": "one\n", "src/t.rs": "one\n"})
    assert codes(found) == ["F7"]
    assert found[0].repair is None


def test_f7_a_superseded_by_line_is_clean(verb):
    old = doc("2026-11-01-old", status="superseded", body="**Superseded by:** [[2026-11-05-new]]\n")
    assert run(verb, [old]) == []


def test_f8_a_file_citing_an_ended_entry_by_key_or_path(verb):
    old = doc("2026-11-01-old", status="superseded", body="**Superseded by:** [[n]]\n")
    gone = doc("2026-11-02-gone", status="dropped", body="why\n")
    files = {
        "docs/guide.md": "see [[2026-11-01-old]]\n",
        "src/x.rs": f"// {BOX_DIR}/2026-11-02-gone.md\n",
        "src/fine.rs": "nothing\n",
    }
    found = run(verb, [old, gone], files)
    assert sorted((f.code, f.entry) for f in found) == [("F8", "docs/guide.md"), ("F8", "src/x.rs")]


def test_f8_a_successor_naming_the_superseded_key_is_not_a_finding(verb):
    old = doc("2026-11-01-old", status="superseded", body="**Superseded by:** [[2026-11-05-new]]\n")
    new = doc("2026-11-05-new", anchors=[anchor("src/s.rs")],
              body="**Scope:** x\n**Supersedes:** [[2026-11-01-old]]\n")
    files = {
        "src/s.rs": "one\n",
        f"{BOX_DIR}/2026-11-05-new.md": "**Supersedes:** [[2026-11-01-old]]\n",
    }
    assert run(verb, [old, new], files) == []


OLD = "docs/adrs/2026-08-27-negative-results-name-their-scope.md"


def test_f9_a_file_citing_an_old_adr_path(verb):
    found = run(verb, [], {"docs/conventions/x.md": f"see {OLD} for why\n"})
    assert codes(found) == ["F9"]
    assert found[0].entry == "docs/conventions/x.md" and OLD in found[0].text


def test_f9_the_deleted_note_is_accepted(verb):
    text = f"{OLD} (deleted; git log --all -- {OLD} finds it)\n"
    assert run(verb, [], {"docs/conventions/x.md": text}) == []


def test_f9_the_deleted_note_must_name_the_same_path(verb):
    other = "docs/adrs/2026-01-01-other.md"
    text = f"{OLD} (deleted; git log --all -- {other} finds it)\n"
    assert codes(run(verb, [], {"docs/conventions/x.md": text})) == ["F9"]


@pytest.mark.parametrize(
    "path",
    [
        "docs/research/evidence/run1/out.txt",
        "docs/trackers/ecc-integration/evidence/a.md",
        ".codescout/audit/ripper-1.jsonl",
        "docs/evals/data/run/result.json",
        "some/dir/log.jsonl",
        "CHANGELOG.md",
    ],
)
def test_f9_recorded_evidence_is_not_scanned(verb, path):
    assert run(verb, [], {path: f"see {OLD}\n"}) == []


def test_f9_a_markdown_file_under_evals_data_is_scanned(verb):
    assert codes(run(verb, [], {"docs/evals/data/notes.md": f"see {OLD}\n"})) == ["F9"]


def test_f9_the_glob_is_not_a_citation(verb):
    assert run(verb, [], {"src/librarian/x.rs": 'glob("**/docs/adrs/*.md")\n'}) == []


def test_f9_an_entry_of_the_box_naming_its_source_is_skipped(verb):
    files = {f"{BOX_DIR}/2026-11-23-old.md": f"source: {OLD}\n"}
    assert run(verb, [], files) == []


def test_f9_a_not_citations_file_is_skipped(verb):
    path = "src/librarian/classify.rs"
    verb.NOT_CITATIONS = (*verb.NOT_CITATIONS, path)
    assert run(verb, [], {path: f"{OLD}\n"}) == []


def test_f10_two_decisions_sharing_an_anchor_target_are_a_note(verb):
    docs = [doc("2026-11-01-a", anchors=[anchor("src/s.rs")]),
            doc("2026-11-02-b", anchors=[anchor("src/s.rs")])]
    found = run(verb, docs, {"src/s.rs": "one\n"})
    assert codes(found) == ["F10"]
    assert found[0].note is True
    assert "2026-11-01-a" in found[0].text and "2026-11-02-b" in found[0].text


def test_f10_an_ended_decision_does_not_share(verb):
    docs = [doc("2026-11-01-a", anchors=[anchor("src/s.rs")]),
            doc("2026-11-02-b", status="superseded", anchors=[anchor("src/s.rs")],
                body="**Superseded by:** [[2026-11-01-a]]\n")]
    assert run(verb, docs, {"src/s.rs": "one\n"}) == []


def test_a_binary_file_in_the_scan_is_skipped(verb):
    found = run(verb, [], {"data/blob.bin": None, "docs/x.md": "plain\n"}, tracked=["data/blob.bin", "docs/x.md"])
    assert found == []


def test_the_docstring_lists_the_findings(verb):
    first, *rest = verb.__doc__.splitlines()
    assert first.startswith("Check the decisions box")
    text = "\n".join(rest)
    for n in range(1, 11):
        assert f"F{n}" in text


# -- fix round 1 -------------------------------------------------------------------------------


def test_f9_a_relative_link_is_a_citation(verb):
    rel = "../adrs/2026-08-27-negative-results-name-their-scope.md"
    found = run(verb, [], {"docs/research/x.md": f"[the ADR]({rel})\n"})
    assert codes(found) == ["F9"] and rel in found[0].text
    deep = "../../../adrs/2026-08-27-negative-results-name-their-scope.md"
    assert codes(run(verb, [], {"docs/a/b/x.md": f"[the ADR]({deep})\n"})) == ["F9"]


def test_f9_a_relative_link_with_its_deleted_note_is_accepted(verb):
    rel = "../adrs/2026-08-27-negative-results-name-their-scope.md"
    text = f"{rel} (deleted; git log --all -- {rel} finds it)\n"
    assert run(verb, [], {"docs/research/x.md": text}) == []
    wrong = f"{rel} (deleted; git log --all -- {OLD} finds it)\n"
    assert codes(run(verb, [], {"docs/research/x.md": wrong})) == ["F9"]


def test_f9_a_relative_link_beside_a_literal_path_is_still_found(verb):
    rel = "../adrs/2026-01-01-other.md"
    text = f"{OLD} (deleted; git log --all -- {OLD} finds it) and {rel}\n"
    found = run(verb, [], {"docs/x.md": text})
    assert codes(found) == ["F9"] and rel in found[0].text and OLD not in found[0].text


def test_read_text_returns_a_utf_8_file(verb, tmp_path):
    f = tmp_path / "a.txt"
    f.write_bytes("héllo\n".encode())
    assert verb.read_text(str(f)) == "héllo\n"


def test_read_text_skips_a_binary_file(verb, tmp_path):
    f = tmp_path / "a.bin"
    f.write_bytes(b"abc\0def")
    assert verb.read_text(str(f)) is None


def test_read_text_skips_latin_1_text(verb, tmp_path):
    f = tmp_path / "a.txt"
    f.write_bytes("caf\xe9 \xff\n".encode("latin-1"))
    assert verb.read_text(str(f)) is None


def test_read_text_skips_a_file_over_2_mb(verb, tmp_path):
    f = tmp_path / "big.txt"
    f.write_bytes(b"a" * (2 * 1024 * 1024 + 1))
    assert verb.read_text(str(f)) is None


def test_read_text_skips_a_missing_file(verb, tmp_path):
    assert verb.read_text(str(tmp_path / "nope.txt")) is None


def test_the_box_folder_comes_from_the_door(verb):
    verb.fake.box.dir = lambda: "elsewhere/adr"
    files = {"elsewhere/adr/e.md": f"source: {OLD}\n", f"{BOX_DIR}/e.md": f"source: {OLD}\n"}
    found = run(verb, [], files)
    assert [f.entry for f in found] == [f"{BOX_DIR}/e.md"]


@pytest.mark.parametrize(
    "label,code,kwargs",
    [
        ("**Scope:**", "F5", {}),
        ("**Unanchored:**", "F2", {}),
    ],
)
def test_a_label_inside_prose_does_not_count(verb, label, code, kwargs):
    body = f"The line `{label}` is what a decision needs, and {label} here is prose.\n"
    if code == "F2":
        body = "**Scope:** x\n" + body
    found = run(verb, [doc("2026-11-01-a", body=body)])
    assert code in codes(found)


def test_a_superseded_by_label_inside_prose_does_not_count(verb):
    body = "Later the line `**Superseded by:**` will say it; **Superseded by:** is not here.\n"
    found = run(verb, [doc("2026-11-01-old", status="superseded", body=body)])
    assert codes(found) == ["F7"]


def test_a_label_at_the_start_of_a_line_counts(verb):
    body = "text\n  **Scope:** indented is fine\n**Unanchored:** why\n"
    assert run(verb, [doc("2026-11-01-a", body=body)]) == []


def test_tracked_paths_drops_a_repeated_path(verb, tmp_path):
    write_index(tmp_path / ".git", build_index(2, [("a.txt", False), ("a.txt", False), ("b.txt", False)]))
    assert verb.tracked_paths(str(tmp_path)) == ["a.txt", "b.txt"]


@pytest.mark.parametrize("sig", [b"link", b"sdir"])
def test_tracked_paths_refuses_a_link_or_sdir_extension(verb, tmp_path, sig):
    ext = sig + struct.pack(">I", 4) + b"abcd"
    write_index(tmp_path / ".git", build_index(2, [("a.txt", False)], ext))
    with pytest.raises(verb.Refusal, match=sig.decode()):
        verb.tracked_paths(str(tmp_path))


def test_tracked_paths_accepts_other_extensions(verb, tmp_path):
    ext = b"TREE" + struct.pack(">I", 4) + b"abcd"
    write_index(tmp_path / ".git", build_index(2, [("a.txt", False)], ext))
    assert verb.tracked_paths(str(tmp_path)) == ["a.txt"]


# -- final fix wave ----------------------------------------------------------------------------


def test_f6_a_move_hands_both_paths_over_in_repair(verb):
    text = "alpha\n"
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/old/lib.rs", text)])], {"src/new/lib.rs": text})
    assert codes(found) == ["F6"]
    assert found[0].repair == {"from": "src/old/lib.rs", "to": "src/new/lib.rs"}


def test_f6_by_hand_names_the_anchor_and_no_new_path(verb):
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/old/lib.rs#thing")])], {})
    assert codes(found) == ["F6"]
    assert found[0].repair == {"from": "src/old/lib.rs#thing", "to": None}


def test_f6_a_file_with_another_basename_and_the_same_hash_is_not_a_move(verb):
    text = "alpha\n"
    found = run(verb, [doc("2026-11-01-a", anchors=[anchor("src/old/lib.rs", text)])], {"src/new/other.rs": text})
    assert codes(found) == ["F6"]
    assert "re-anchor by hand" in found[0].text and "moved to" not in found[0].text
    assert found[0].repair["to"] is None


@pytest.mark.parametrize("status", ["superseded", "dropped"])
def test_f3_and_f6_skip_an_ended_entry(verb, status):
    big = "line\n" * 501
    files = {"src/big.rs": big}
    anchors = [anchor("src/big.rs", big), anchor("src/gone.rs")]
    body = "**Scope:** x\n**Superseded by:** [[2026-11-02-b]]\n"
    live = doc("2026-11-01-a", anchors=anchors, body=body)
    assert sorted(codes(run(verb, [live], files))) == ["F3", "F6"]
    ended = doc("2026-11-01-a", status=status, anchors=anchors, body=body)
    assert run(verb, [ended], files) == []


def test_a_codescout_error_prints_not_done_and_exits_2(verb, tmp_path, monkeypatch, capsys):
    write_index(tmp_path / ".git", build_index(2, []))
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))

    def boom(**filters):
        raise verb.codescout.CodescoutError("door shut")

    verb.fake.doc.find_iter = boom
    assert verb.main([]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — codescout failed: door shut")


def test_entries_leave_out_a_copy_of_the_box_under_a_worktree(verb):
    real = doc("2026-11-01-a")
    copy = doc("2026-11-01-b")
    copy["rel_path"] = f".worktrees/x/{BOX_DIR}/2026-11-01-b.md"
    verb.fake.docs.update({real["key"]: real, copy["key"]: copy})
    assert [verb.key_of(d) for d in verb.entries(ROOT)] == ["2026-11-01-a"]

def test_entries_read_the_row_of_a_project_scope_find_by_its_key_and_rel_path(verb):
    # The shape the real helper returns for a row that its key names alone: no `id`, no `abs_path`.
    # A fake that answered with both let `codescout box adr check` die of a KeyError on every call
    # and stay green. What the script fetches is what this test pins.
    d = doc("2026-11-01-a")
    verb.fake.docs[d["key"]] = d
    assert [verb.key_of(x) for x in verb.entries(ROOT)] == ["2026-11-01-a"]
    assert verb.fake.gets == [{"id": "2026-11-01-a", "full": True}]


def test_a_row_that_carries_an_id_is_fetched_by_the_id_and_not_by_the_key(verb):
    # The derived read gives an `id` only where the key cannot name the document alone, and a get by
    # that key is refused: 17 rows have no key and 52 share one in this checkout (2026-11-23).
    d = doc("2026-11-01-a")
    d["id"] = "id-a"
    verb.fake.docs["id-a"] = d
    verb.fake.ambiguous.add("2026-11-01-a")
    assert [verb.key_of(x) for x in verb.entries(ROOT)] == ["2026-11-01-a"]
    assert verb.fake.gets == [{"id": "id-a", "full": True}]


def test_the_key_of_a_document_with_no_key_is_the_stem_of_its_rel_path(verb):
    d = doc("2026-11-01-a")
    d["key"] = None
    assert verb.key_of(d) == "2026-11-01-a"


def test_entries_still_read_a_row_of_the_old_catalog_with_an_id_and_an_abs_path(verb):
    legacy = doc("2026-11-01-a")
    legacy["id"] = "id-a"
    legacy["abs_path"] = f"{ROOT}/{BOX_DIR}/2026-11-01-a.md"
    del legacy["key"], legacy["rel_path"]
    verb.fake.docs["id-a"] = legacy

    def find_iter(*, page=200, **filters):
        row = {"id": "id-a", "title": "a", "status": "accepted", "abs_path": legacy["abs_path"]}
        return iter([row])

    verb.fake.doc.find_iter = find_iter
    assert [verb.key_of(x) for x in verb.entries(ROOT)] == ["2026-11-01-a"]




def test_the_find_filter_and_the_readme_path_follow_the_box_folder(verb):
    other = "elsewhere/decisions"
    verb.fake.box.dir = lambda: other
    inside, outside = doc("2026-11-01-a"), doc("2026-11-01-b")
    inside["rel_path"] = f"{other}/2026-11-01-a.md"
    verb.fake.docs.update({inside["key"]: inside, outside["key"]: outside})
    seen = []

    def find_iter(*, page=200, **filters):
        seen.append(filters)
        readme = {**README, "rel_path": f"{other}/readme.md"}
        return iter([row_of(readme)] + [row_of(d) for d in (inside, outside)])

    verb.fake.doc.find_iter = find_iter
    assert [verb.key_of(d) for d in verb.entries(ROOT)] == ["2026-11-01-a"]
    assert f'"{other}/"' in json.dumps(seen)
    text = "line\n" * 11
    files = {
        f"{other}/readme.md": "Anchor line limit: 10.\n",
        f"{BOX_DIR}/readme.md": "Anchor line limit: 100.\n",
        "src/m.rs": text,
    }
    assert codes(run(verb, [doc("2026-11-01-a", anchors=[anchor("src/m.rs", text)])], files)) == ["F3"]


def test_old_adr_scans_a_long_run_of_path_characters_in_linear_time(verb):
    text = "/a" * 100_000 + "adrs/"
    start = time.perf_counter()
    found = run(verb, [], {"docs/x.md": text})
    assert time.perf_counter() - start < 2
    assert found == []


@pytest.mark.parametrize(
    "text,want",
    [
        ("../adrs/2026-01-01-x.md", "../adrs/2026-01-01-x.md"),
        ("docs/adrs/2026-01-01-x.md", "docs/adrs/2026-01-01-x.md"),
        ("(adrs/2026-01-01-x.md)", "adrs/2026-01-01-x.md"),
        ("foo-adrs/2026-01-01-x.md", None),
    ],
)
def test_old_adr_matches_a_path_and_not_a_longer_name(verb, text, want):
    assert [m.group(0) for m in verb.OLD_ADR.finditer(text)] == ([want] if want else [])
