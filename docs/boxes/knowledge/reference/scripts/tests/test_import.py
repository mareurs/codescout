"""Tests for the `import` verb of the `knowledge/reference` collection.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`: no test runs a real
binary or touches the real ledger. The topics are real files in a temporary project root, because
the verb reads them.
"""
import importlib.util
import io
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "import.py"
REPO = next((p for p in Path(__file__).resolve().parents if (p / "Cargo.toml").is_file()), None)
assert REPO is not None, f"no folder above {__file__} holds Cargo.toml"
HELPER_PATH = REPO / "src" / "cli" / "py" / "codescout.py"
BOX_DIR = "docs/boxes/knowledge/reference"
REFUSAL = "NOT DONE — "

TOPIC = """# Gate speed

Why the gate is slow.

## Why

Cargo builds twice.

## How to read it

- `sccache` helps.

```
## Not a heading
```
"""


class FakeCodescout(types.ModuleType):
    """A stand-in for the helper module: records every add and answers from queued rows."""

    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.adds = []
        self.rows = []
        self.add_error = None
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                return iter(fake.rows)

        class Box:
            def key(self):
                return "knowledge/reference"

            def dir(self):
                return BOX_DIR

            def add(self, **fields):
                if fake.add_error:
                    raise fake.CodescoutError(fake.add_error)
                fake.adds.append(fields)
                return "gate-speed"

        self.doc = Doc()
        self.box = Box()


@pytest.fixture
def world(monkeypatch, tmp_path):
    fake = FakeCodescout()
    spec = importlib.util.spec_from_file_location("codescout_helper_under_test", HELPER_PATH)
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    fake.read_input = helper.read_input
    fake.InputError = helper.InputError
    monkeypatch.setitem(sys.modules, "codescout", fake)
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    spec = importlib.util.spec_from_file_location("reference_import_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    fake.root = tmp_path
    return fake


def topic(world, name="gate-speed", text=TOPIC, anchors=None, metadata=None):
    path = world.root / ".codescout" / "memories" / (name + ".md")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    if anchors:
        body = "".join(f'[[anchors]]\npath = "{p}"\nhash = "abc"\n\n' for p in anchors)
        path.with_suffix(".anchors.toml").write_text("# sidecar\n\n" + body, encoding="utf-8")
    if metadata:
        path.with_suffix(".metadata.toml").write_text(f'updated = "{metadata}"\nupdated_hash = "x"\n', encoding="utf-8")


def run(world, monkeypatch, capsys, args):
    monkeypatch.setattr(sys, "argv", ["import.py", args])
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main()
    return code, capsys.readouterr().out


def test_a_dry_run_writes_nothing_and_says_so(world, monkeypatch, capsys):
    topic(world)
    code, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed"}')
    assert code == 0 and world.adds == []
    assert "dry run: nothing written" in out


def test_apply_files_the_topic_whole_and_prints_the_key(world, monkeypatch, capsys):
    topic(world)
    code, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true, "revisit_by": "2027-03-14"}')
    assert code == 0
    [add] = world.adds
    assert add["kind"] == "reference" and add["status"] == "in-force"
    assert add["fields"] == {"revisit_by": "2027-03-14"}
    assert add["title"] == "Gate speed"
    # no body byte is lost: everything after the H1 line is in the entry, behind one added line
    original = TOPIC.split("\n", 1)[1].lstrip("\n")
    assert add["body"].endswith("\n\n" + original)
    assert add["body"].startswith("**Moved from the topic `gate-speed` on ")
    assert "\ngate-speed\n" in "\n" + out


def test_the_anchors_of_the_sidecar_become_one_command_line(world, monkeypatch, capsys):
    topic(world, anchors=["src/a.rs", "src/b.rs"])
    _, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert "codescout box knowledge/reference reaffirm gate-speed --anchor src/a.rs --anchor src/b.rs" in out


def test_a_topic_without_a_sidecar_prints_no_anchor_line(world, monkeypatch, capsys):
    topic(world)
    _, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert "next, anchors" not in out and "next, stub" in out


def test_the_updated_date_of_the_metadata_sidecar_is_named(world, monkeypatch, capsys):
    topic(world, metadata="2026-12-08")
    run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert "The topic was last updated 2026-12-08." in world.adds[0]["body"]


def test_colliding_heading_is_renamed(world, monkeypatch, capsys):
    topic(world)
    world.rows = [{"title": "Why", "rel_path": f"{BOX_DIR}/why.md"}]
    code, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert code == 0
    body = world.adds[0]["body"]
    assert "## Gate speed: Why\n" in body and "## How to read it\n" in body
    assert "## Not a heading" not in body.replace("```\n## Not a heading\n```", "")  # the fenced line is untouched
    assert "rename heading 'Why' -> 'Gate speed: Why'" in out


def test_a_heading_repeated_inside_the_topic_is_renamed_once(world, monkeypatch, capsys):
    topic(world, text="# T\n\n## A\n\nx\n\n## A\n\ny\n")
    run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    body = world.adds[0]["body"]
    assert body.count("## A\n") == 1 and "## T: A\n" in body


def test_two_topics_with_the_same_headings_both_file(world, monkeypatch, capsys):
    topic(world, "one", "# One\n\n## Why\n\nx\n")
    topic(world, "two", "# Two\n\n## Why\n\ny\n")
    run(world, monkeypatch, capsys, '{"topic": "one", "apply": true}')
    world.rows = [{"title": "Why", "rel_path": f"{BOX_DIR}/why.md"}]  # the core made `Why` a child of the first
    code, _ = run(world, monkeypatch, capsys, '{"topic": "two", "apply": true}')
    assert code == 0
    assert "## Two: Why\n" in world.adds[1]["body"]


def test_a_topic_without_a_title_line_takes_its_last_name(world, monkeypatch, capsys):
    topic(world, "research/plain", "just text\n")
    run(world, monkeypatch, capsys, '{"topic": "research/plain", "apply": true}')
    assert world.adds[0]["title"] == "plain"


def test_a_live_entry_with_the_same_title_refuses(world, monkeypatch, capsys):
    topic(world)
    world.rows = [{"title": "gate speed!", "rel_path": f"{BOX_DIR}/gate-speed.md"}]
    code, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert code == 2 and out.startswith(REFUSAL) and world.adds == []


def test_a_stub_refuses(world, monkeypatch, capsys):
    topic(world, text="# Gotchas\n\nThe gotchas moved to the box `laws` on 2026-11-23.\n")
    code, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert code == 2
    assert world.adds == [] and "is a stub already" in out


def test_a_missing_topic_and_a_bad_name_refuse(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, '{"topic": "nothing"}')
    assert code == 2 and out.startswith(REFUSAL)
    code, out = run(world, monkeypatch, capsys, '{"topic": "../etc/passwd"}')
    assert code == 2 and "topic name" in out


def test_a_refusal_of_the_core_is_relayed(world, monkeypatch, capsys):
    topic(world)
    world.add_error = "a body with no `## ` headings is over the cap"
    code, out = run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert code == 2 and (REFUSAL + "codescout failed:") in out


def test_a_body_over_the_cap_gets_a_prefix_on_every_heading(world, monkeypatch, capsys):
    big = "# Big topic\n\n## Done\n\n" + ("x " * 3000) + "\n\n## Traps\n\n" + ("y " * 3000) + "\n"
    topic(world, "big", big)
    code, out = run(world, monkeypatch, capsys, '{"topic": "big", "apply": true}')
    assert code == 0
    body = world.adds[0]["body"]
    assert "## Big topic: Done\n" in body and "## Big topic: Traps\n" in body
    assert "rename heading 'Done' -> 'Big topic: Done'" in out


def test_a_body_under_the_cap_keeps_its_headings(world, monkeypatch, capsys):
    topic(world)
    run(world, monkeypatch, capsys, '{"topic": "gate-speed", "apply": true}')
    assert "## Why\n" in world.adds[0]["body"]


def test_a_long_title_gives_a_short_prefix_so_no_child_key_equals_the_index_key(world, monkeypatch, capsys):
    title = "Cross-harness session messaging and wake paths (measured 2026-10-29)"
    big = f"# {title}\n\n## Summary table\n\n" + ("x " * 3000) + "\n\n## Method\n\n" + ("y " * 3000) + "\n"
    topic(world, "long", big)
    run(world, monkeypatch, capsys, '{"topic": "long", "apply": true}')
    body = world.adds[0]["body"]
    assert "## Cross-harness session: Summary table\n" in body
    assert world.verb.short_title(title) == "Cross-harness session"
    assert world.verb.short_title("Short") == "Short"
    assert world.verb.short_title("Box core part 1: what was deferred") == "Box core part 1"


def test_a_section_over_the_cap_is_cut_into_numbered_parts_and_no_paragraph_is_lost(world, monkeypatch, capsys):
    paras = [f"paragraph {i} " + ("w " * 400) for i in range(14)]  # about 14 x 810 B
    big = "# Huge\n\n## Remaining\n\n" + "\n\n".join(paras) + "\n"
    topic(world, "huge", big)
    code, _ = run(world, monkeypatch, capsys, '{"topic": "huge", "apply": true}')
    assert code == 0
    body = world.adds[0]["body"]
    assert "## Huge: (1 of 2) Remaining\n" in body and "## Huge: (2 of 2) Remaining\n" in body
    assert all(p in body for p in paras)
    assert body.index(paras[0]) < body.index(paras[-1])


def test_a_code_fence_is_not_cut(world):
    verb = world.verb
    fenced = "```\n" + "\n\n".join(["inside"] * 3) + "\n```"
    text = "## A\n\n" + fenced + "\n\n" + "\n\n".join(["z " * 2000, "z " * 2000])
    out = verb.split_oversize_sections(text)
    assert fenced in out


def test_a_long_list_with_no_blank_line_is_cut_at_line_boundaries(world):
    items = [f"{i}. item {i} " + ("v " * 300) for i in range(30)]  # about 30 x 610 B, no blank line
    out = world.verb.split_oversize_sections("## Remaining\n\n" + "\n".join(items) + "\n")
    assert "## (1 of 3) Remaining" in out or "## (1 of 2) Remaining" in out
    assert all(item in out for item in items)
    assert max(len(sec.encode()) for sec in out.split("\n\n## ")) <= world.verb.ENTRY_CAP


def test_the_parts_of_a_section_with_a_long_heading_differ_before_the_key_cut(world):
    """A key is the title cut at about 58 characters. With the part marker after the heading, two parts
    of one long heading got the same key and the core refused the add; the marker comes first."""
    heading = "One test per branch; both sides of every condition and of every other thing we test"
    paras = ["p%d " % i + ("w " * 2000) for i in range(3)]
    out = world.verb.split_oversize_sections(f"## {heading}\n\n" + "\n\n".join(paras) + "\n")
    titles = [line[3:] for line in out.splitlines() if line.startswith("## ")]
    assert len(titles) >= 2
    prefix = "Test-Design Discipline: "
    cut = [(prefix + t)[:58] for t in titles]
    assert len(set(cut)) == len(cut), cut
