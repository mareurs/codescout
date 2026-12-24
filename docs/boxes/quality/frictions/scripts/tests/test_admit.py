"""Tests for the `admit` verb of the `frictions` box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`. The fake keeps the
entries of the collection in a dict, applies each `update` to it, and can run a hook after an
update, so a number taken by another session between the read and the write can be simulated.
"""
import importlib.util
import io
import json
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "admit.py"
BOX_DIR = "docs/boxes/quality/frictions"
REFUSAL = "NOT DONE — "

GOOD_BODY = """**Observed:** the tool said nothing.

**Query:** `SELECT 1`

**Window:** 2026-11-01 to 2026-11-20 UTC

**Corpus:** 120 rows

**Recovery sample:**

- row 1: fixed on the next call
- row 2: fixed on the next call
- row 3: needed two calls
- row 4: routed around
- row 5: abandoned
"""


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self, root):
        super().__init__("codescout")
        self.root = root
        self.lists = 0
        self.docs = {}
        self.updates = []
        self.gets = 0
        self.after_update = None
        # The derived read of an opted-in checkout: rows and heads name a document by `rel_path`
        # and `key`, with no `id` and no `abs_path` (E4c-2).
        self.derived = False
        fake = self

        def named(row):
            if not fake.derived:
                return row
            row = dict(row)
            abs_path = row.pop("abs_path")
            row["rel_path"] = abs_path[len(fake.root) + 1 :]
            row["key"] = row.pop("id")
            return row

        class Doc:
            def find_iter(self, *, page=200, **filters):
                if BOX_DIR not in json.dumps(filters):
                    raise AssertionError(f"unexpected find: {filters}")
                rows = [
                    {"id": "readme-id", "title": "frictions", "status": "active", "kind": "collection",
                     "abs_path": f"{fake.root}/{BOX_DIR}/readme.md"}
                ]
                for d in fake.docs.values():
                    rows.append({k: d[k] for k in ("id", "title", "status", "abs_path")} | {"kind": "entry"})
                return iter([named(r) for r in rows])

            def get(self, **args):
                if args["id"] == "readme-id":
                    raise AssertionError("the readme is not an entry")
                fake.gets += 1
                d = fake.docs[args["id"]]
                return named({k: (dict(d[k]) if k == "extra" else d[k])
                              for k in ("id", "title", "status", "abs_path", "extra", "body")})

            def update(self, *, id, patch):
                fake.updates.append((id, patch))
                d = fake.docs[id]
                if "status" in patch:
                    d["status"] = patch["status"]
                d["extra"].update(patch.get("extra", {}))
                if "body" in patch:
                    d["body"] = patch["body"]
                if fake.after_update:
                    hook, fake.after_update = fake.after_update, None
                    hook(id)
                return {"id": id, "updated": True}

        class Box:
            def key(self):
                return "frictions"

            def dir(self):
                return BOX_DIR

        self.doc = Doc()
        self.box = Box()

    def run(self, *argv):
        """`codescout box --project <root> <key> list --all --json`: one call for all entries. Each entry's file is
        written here, so a script that reads a body from disk sees the state of this moment."""
        assert argv == ("box", "--project", self.root, self.box.key(), "list", "--all", "--json"), argv
        self.lists += 1
        entries = []
        for key, d in self.docs.items():
            rel = f"{BOX_DIR}/{key}.md"
            path = Path(self.root) / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f"---\nstatus: {d['status']}\n---\n\n{d['body']}", encoding="utf-8")
            entries.append(
                {"key": key, "title": d["title"], "status": d["status"], "path": rel,
                 "archived": d.get("archived", False), "tags": d.get("tags", []),
                 "fields": {k: v for k, v in d["extra"].items() if k != "entry_kind"}}
            )
        return {"schema_version": 1, "shown": True, "entries": entries}

    def add(self, key, status="open", fr=None, body=None, title=None):
        extra = {"entry_kind": "friction"}
        if fr:
            extra["fr"] = fr
        self.docs[key] = {
            "id": key,
            "title": title or f"Title of {key}",
            "status": status,
            "abs_path": f"{self.root}/{BOX_DIR}/{key}.md",
            "extra": extra,
            "body": body if body is not None else f"## {fr} — Title of {key}\n\ntext\n",
        }


@pytest.fixture
def world(monkeypatch, tmp_path):
    fake = FakeCodescout(str(tmp_path))
    monkeypatch.setitem(sys.modules, "codescout", fake)
    monkeypatch.setenv("CODESCOUT_PROJECT", fake.root)
    spec = importlib.util.spec_from_file_location("frictions_admit_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    return fake


def run(world, monkeypatch, capsys, argv):
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main(argv)
    return code, capsys.readouterr().out


def test_admit_gives_the_next_fr_and_writes_the_heading(world, monkeypatch, capsys):
    world.add("2026-11-10-a", fr="FR-1")
    world.add("2026-11-10-b", fr="FR-3", status="fixed-verified")
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="The tool says nothing")
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 0, out
    assert len(world.updates) == 1
    entry_id, patch = world.updates[0]
    assert entry_id == "2026-11-21-new"
    assert patch["status"] == "open"
    assert patch["extra"] == {"fr": "FR-4"}
    assert patch["body"] == "## FR-4 — The tool says nothing\n\n" + GOOD_BODY


def test_admit_reads_rows_named_by_rel_path_and_key(world, monkeypatch, capsys):
    # On an opted-in checkout `find` and `get` name an entry by `rel_path` and `key`, with no `id`
    # and no `abs_path`: the entry is found by its key, read and written through it, and the rival
    # check tells it from the others by key.
    world.derived = True
    world.add("2026-11-10-a", fr="FR-1")
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="The tool says nothing")
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 0, out
    [(entry_id, patch)] = world.updates
    assert entry_id == "2026-11-21-new"
    assert patch["extra"] == {"fr": "FR-2"}


def test_admit_reads_one_entry_by_itself_and_the_rest_with_one_call_per_pass(
    world, monkeypatch, capsys
):
    for n in range(1, 30):
        world.add(f"2026-11-10-e{n}", fr=f"FR-{n}")
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY)
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 0, out
    assert (world.gets, world.lists) == (1, 2)


def test_the_first_promotion_of_an_empty_collection_is_fr_1(world, monkeypatch, capsys):
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY)
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 0, out
    assert world.updates[0][1]["extra"] == {"fr": "FR-1"}
    assert world.verb.next_fr([]) == "FR-1"


def test_next_fr_reads_the_field_and_the_first_heading(world):
    entries = [
        {"extra": {"fr": "FR-2"}, "body": "no heading"},
        {"extra": {}, "body": "---\n\n## FR-9 — only a heading\n"},
        {"body": "## FR-4 — no extra key at all"},
    ]
    assert world.verb.next_fr(entries) == "FR-10"


def test_admit_refuses_a_body_without_the_evidence_parts_and_names_each_missing_part(
    world, monkeypatch, capsys
):
    world.add("2026-11-21-new", status="inbox", body="Just some text.\n")
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 2
    assert out.startswith(REFUSAL)
    for part in ("**Query:**", "**Window:**", "**Corpus:**", "**Recovery sample:**", "five recovery lines"):
        assert part in out
    assert world.updates == []


def test_four_recovery_lines_are_not_enough(world, monkeypatch, capsys):
    four = GOOD_BODY.replace("- row 5: abandoned\n", "")
    world.add("2026-11-21-new", status="inbox", body=four)
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 2
    assert "five recovery lines" in out
    assert "**Query:**" not in out
    assert world.updates == []
    assert world.verb.missing_parts(GOOD_BODY) == []


def test_recovery_lines_after_the_next_label_do_not_count(world):
    body = GOOD_BODY.replace("- row 5: abandoned\n", "\n**Notes:**\n\n- row 5: abandoned\n")
    assert world.verb.missing_parts(body) == ["five recovery lines"]


def test_a_label_with_no_text_is_missing_and_named(world, monkeypatch, capsys):
    empty = "**Query:**\n\n**Window:**\n\n**Corpus:**\n\n**Recovery sample:**\n\n" + "- a\n" * 5
    assert world.verb.missing_parts(empty) == [
        "**Query:** has no text",
        "**Window:** has no text",
        "**Corpus:** has no text",
    ]
    world.add("2026-11-21-new", status="inbox", body=empty)
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert (code, out.startswith(REFUSAL)) == (2, True)
    assert "**Query:** has no text" in out
    assert world.updates == []


def test_text_under_a_label_may_follow_in_the_next_paragraph(world):
    body = GOOD_BODY.replace("**Query:** `SELECT 1`", "**Query:**\n\n`SELECT 1`")
    assert world.verb.missing_parts(body) == []


def test_empty_bullets_do_not_count_as_recovery_lines(world):
    tail = "- row 3: needed two calls\n- row 4: routed around\n- row 5: abandoned\n"
    body = GOOD_BODY.replace(tail, "- \n- \n- \n")  # two real bullets stay: five lines, three empty
    assert world.verb.missing_parts(body) == ["five recovery lines"]



def test_admit_refuses_an_entry_that_is_not_inbox(world, monkeypatch, capsys):
    world.add("2026-11-10-a", status="open", fr="FR-1", body=GOOD_BODY)
    code, out = run(world, monkeypatch, capsys, ["2026-11-10-a"])
    assert code == 2
    assert out.startswith(REFUSAL)
    assert "inbox" in out
    assert world.updates == []


def test_admit_refuses_an_unknown_key(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-nothing"])
    assert (code, out.startswith(REFUSAL)) == (2, True)


def test_two_sequential_promotions_get_different_numbers(world, monkeypatch, capsys):
    world.add("2026-11-21-one", status="inbox", body=GOOD_BODY, title="One")
    world.add("2026-11-21-two", status="inbox", body=GOOD_BODY, title="Two")
    assert run(world, monkeypatch, capsys, ["2026-11-21-one"])[0] == 0
    assert run(world, monkeypatch, capsys, ["2026-11-21-two"])[0] == 0
    assert world.docs["2026-11-21-one"]["extra"]["fr"] == "FR-1"
    assert world.docs["2026-11-21-two"]["extra"]["fr"] == "FR-2"


def test_a_number_taken_between_read_and_write_is_bumped(world, monkeypatch, capsys):
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="Mine")

    def other_session_takes_it(id):
        world.add("2026-11-21-other", status="open", fr=world.docs[id]["extra"]["fr"])

    world.after_update = other_session_takes_it
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 0, out
    mine = world.docs["2026-11-21-new"]
    assert mine["extra"]["fr"] == "FR-2"
    assert mine["body"].startswith("## FR-2 — Mine\n\n")
    assert "FR-1" not in mine["body"].splitlines()[0]
    assert "FR-2" in out


def test_a_number_that_stays_taken_is_refused_after_three_tries(world, monkeypatch, capsys):
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="Mine")
    count = {"n": 0}

    def always_taken(id):
        count["n"] += 1
        world.add(f"2026-11-21-rival-{count['n']}", status="open", fr=world.docs[id]["extra"]["fr"])
        world.after_update = always_taken

    world.after_update = always_taken
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 2
    assert out.startswith(REFUSAL)
    assert "2026-11-21-new" in out and "2026-11-21-rival-" in out
    assert len(world.updates) == 3


# The verb names the collection it runs in, so one copy serves a `frictions` collection in any box.
def test_admit_names_the_address_it_runs_under_in_the_unknown_key_refusal(world, monkeypatch, capsys):
    monkeypatch.setattr(world.box, "key", lambda: "other/frictions")
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-nothing"])
    assert code == 2
    assert "`codescout box other/frictions`" in out


def test_admit_names_the_address_it_runs_under_in_the_clash_refusal(world, monkeypatch, capsys):
    monkeypatch.setattr(world.box, "key", lambda: "other/frictions")
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="Mine")
    count = {"n": 0}

    def always_taken(id):
        count["n"] += 1
        world.add(f"2026-11-21-rival-{count['n']}", status="open", fr=world.docs[id]["extra"]["fr"])
        world.after_update = always_taken

    world.after_update = always_taken
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 2
    assert "`codescout box other/frictions check`" in out

def test_admit_prints_the_pathspec_commit_and_does_not_commit(world, monkeypatch, capsys):
    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="The tool says nothing")
    code, out = run(world, monkeypatch, capsys, ["2026-11-21-new"])
    assert code == 0, out
    path = f"{BOX_DIR}/2026-11-21-new.md"
    lines = out.splitlines()
    assert f"git add -- {path}" in lines
    assert f'git commit -m "docs(frictions): 2026-11-21-new is FR-1" -- {path}' in lines
    assert "subprocess" not in vars(world.verb)


def test_admit_prints_the_commit_line_on_stderr_before_it_reads_the_collection_again(
    world, monkeypatch, capsys
):
    # A caller's timeout that cuts the verb after its write, during the re-read that checks for a
    # second holder of the number, still leaves the line that commits the entry.
    # docs/boxes/quality/frictions/2026-12-18-frictions-admit-ran-past-30-s-on-a-230-entry-collection-and.md
    class Cut(Exception):
        pass

    def cut(*argv):
        raise Cut()

    world.add("2026-11-21-new", status="inbox", body=GOOD_BODY, title="Mine")
    world.after_update = lambda id: monkeypatch.setattr(world, "run", cut)
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    with pytest.raises(Cut):
        world.verb.main(["2026-11-21-new"])
    err = capsys.readouterr().err
    path = f"{BOX_DIR}/2026-11-21-new.md"
    assert f"wrote {path} as FR-1" in err, err
    assert f'git add -- {path} && git commit -m "docs(frictions): 2026-11-21-new is FR-1" -- {path}' in err, err


def test_the_module_docstring_first_line_is_the_box_description(world):
    first = world.verb.__doc__.splitlines()[0]
    assert first == (
        "Admit an inbox friction as a verified entry with the next FR-N, and print the commit to run."
    )
