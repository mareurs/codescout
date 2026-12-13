"""Tests for `snapshot.py` of `context-engineering/claude-patterns`: the quote check, the tool diff, the refusals.

A fake `codescout` module goes into `sys.modules` before the verb loads. It has no write method, so a verb
that files, closes or edits an entry fails with an `AttributeError`. Entry files and captures are real files
in `tmp_path`, and no state folder is set: the verb writes no file.
"""
import importlib.util
import json
import sys
import types
from pathlib import Path

VERB_PATH = Path(__file__).resolve().parent.parent / "snapshot.py"
BOX = "context-engineering/claude-patterns"


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self, answer):
        super().__init__("codescout")
        self.answer = answer

        class Box:
            def key(self):
                return BOX

        self.box = Box()

    def run(self, *argv):
        return self.answer


def load(fake):
    sys.modules["codescout"] = fake
    spec = importlib.util.spec_from_file_location("claude_patterns_snapshot", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def entry_body(source, quote):
    return (
        f"---\nkind: entry\nstatus: open\ntitle: t\nsource: {source}\n---\n\n"
        f"**Valid:** dated 2026-12-13\n\n**Quote:** {quote}\n\n**Pattern:** p\n\n**codescout:** c\n"
    )


def setup(tmp_path, monkeypatch, entries):
    """Write `entries` ({key: (source, quote)}); set the env; return the fake's list answer."""
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    monkeypatch.delenv("CODESCOUT_BOX_STATE", raising=False)
    listed = []
    for key, (source, quote) in entries.items():
        rel = f"docs/boxes/{BOX}/{key}.md"
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(entry_body(source, quote), encoding="utf-8")
        listed.append({"key": key, "kind": "pattern", "status": "open", "title": "t", "path": rel})
    return {"entries": listed}


def capture(tmp_path, tools, system="", name="cap"):
    """One capture folder with one request holding `tools` ({name: description})."""
    d = tmp_path / name
    d.mkdir(exist_ok=True)
    req = {
        "model": "m",
        "system": [{"type": "text", "text": system}],
        "messages": [{"role": "user", "content": "hello"}],
        "tools": [{"name": n, "description": desc, "input_schema": {"type": "object"}} for n, desc in tools.items()],
    }
    (d / "req-0001.json").write_text(json.dumps(req), encoding="utf-8")
    return d


def run(tmp_path, monkeypatch, capsys, entries, tools, args=None, system=""):
    answer = setup(tmp_path, monkeypatch, entries)
    cap = capture(tmp_path, tools, system)
    code = load(FakeCodescout(answer)).main([str(cap)] if args is None else args)
    return code, capsys.readouterr().out


def test_a_quote_whose_fragments_all_occur_holds(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("Claude Code/Read", '`Read`: "Do NOT re-read a file you just edited to verify"')},
                    {"Read": "Reads a file. Do NOT re-read a file you just edited to verify — it errors."})
    assert code == 0
    assert "1 hold, 0 changed, 0 not seen" in out
    assert "[[e1]]" not in out


def test_a_missing_fragment_with_its_source_tool_present_is_changed(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("claude-artifacts/edit_version", '"Each old_text must occur exactly once in the document"')},
                    {"mcp__claude-artifacts__edit_version": "Each old_text must appear one time."})
    assert code == 0
    assert "0 hold, 1 changed, 0 not seen" in out
    assert '- changed [[e1]]: not found: "Each old_text must occur exactly once in the document"' in out


def test_a_quote_whose_source_tool_is_absent_is_not_seen(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("chrome-devtools/emulate", '"Each call replaces all emulation settings"')},
                    {"Read": "Reads a file."})
    assert code == 0
    assert "0 hold, 0 changed, 1 not seen" in out
    assert "- not seen [[e1]]: no tool of its source (chrome-devtools/emulate) is in the capture" in out


def test_ellipsis_splits_a_quote_and_escaped_quotes_are_read_as_quotes(tmp_path, monkeypatch, capsys):
    quote = '"Give every new page a <meta name=\\"claude:search\\"> right after its <title> … and other names for it"'
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("claude-artifacts/pages guide", quote)},
                    {"x": "unrelated"},
                    system='Give every new page a <meta name="claude:search"> right after its <title>: two to four '
                           'plain sentences, and other names for it, such as its genre.')
    assert code == 0
    assert "1 hold, 0 changed, 0 not seen" in out


def test_backticks_on_either_side_do_not_break_a_match(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("Claude Code/Skill", '"If a <command-name> block is already present this turn"'),
                     "e2": ("Claude Code/Read", '"call the codescout tool `read_file` instead"')},
                    {"Skill": "If a `<command-name>` block is already present this turn, follow it.",
                     "Read": "IN THIS PROJECT call the codescout tool read_file instead of this one."})
    assert code == 0
    assert "2 hold, 0 changed, 0 not seen" in out


def test_whitespace_differences_do_not_break_a_match(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("Claude Code/Bash", '"run_in_background runs the command detached"')},
                    {"Bash": "`run_in_background` aside, run_in_background runs\n  the command   detached."})
    assert code == 0
    assert "1 hold" in out


def test_without_since_no_tools_are_compared(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys, {}, {"Read": "Reads a file."})
    assert code == 0
    assert "tools since" not in out


def test_since_names_the_tools_that_changed_appeared_or_left(tmp_path, monkeypatch, capsys):
    answer = setup(tmp_path, monkeypatch, {})
    one = capture(tmp_path, {"Read": "a", "Bash": "b", "Gone": "c"}, name="one")
    two = capture(tmp_path, {"Read": "a", "Bash": "b2", "New": "d"}, name="two")
    code = load(FakeCodescout(answer)).main([str(two), "--since", str(one)])
    out = capsys.readouterr().out
    assert code == 0
    assert f"tools since {one}: changed 1 (Bash); added 1 (New); removed 1 (Gone)" in out


def test_the_verb_writes_no_file(tmp_path, monkeypatch, capsys):
    answer = setup(tmp_path, monkeypatch, {"e1": ("Claude Code/Read", '"Reads a file from the disk"')})
    one = capture(tmp_path, {"Read": "Reads a file from the disk"}, name="one")
    two = capture(tmp_path, {"Read": "Reads a file."}, name="two")
    before = sorted(p for p in tmp_path.rglob("*"))
    assert load(FakeCodescout(answer)).main([str(two), "--since", str(one)]) == 0
    assert sorted(p for p in tmp_path.rglob("*")) == before


def test_a_since_capture_that_does_not_exist_is_refused(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys, {}, {"Read": "x"},
                    args=[str(tmp_path / "cap"), "--since", str(tmp_path / "missing")])
    assert code == 2
    assert out.startswith("NOT DONE — ") and "missing does not exist" in out


def test_the_scope_line_names_what_was_searched(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys, {}, {"Read": "Reads a file."})
    assert "Scope: tools[], system and messages of 1 request" in out


def test_no_capture_argument_is_refused(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys, {}, {"Read": "x"}, args=[])
    assert code == 2
    assert out.startswith("NOT DONE — ")


def test_a_folder_without_requests_is_refused(tmp_path, monkeypatch, capsys):
    answer = setup(tmp_path, monkeypatch, {})
    (tmp_path / "empty").mkdir()
    code = load(FakeCodescout(answer)).main([str(tmp_path / "empty")])
    out = capsys.readouterr().out
    assert code == 2
    assert "no req-*.json" in out


def test_min_index_skips_earlier_requests(tmp_path, monkeypatch, capsys):
    answer = setup(tmp_path, monkeypatch, {"e1": ("Claude Code/Read", '"only in the old request text"')})
    cap = capture(tmp_path, {"Read": "only in the old request text"})
    newer = json.loads((cap / "req-0001.json").read_text())
    newer["tools"][0]["description"] = "the new text"
    (cap / "req-0002.json").write_text(json.dumps(newer), encoding="utf-8")
    code = load(FakeCodescout(answer)).main([str(cap), "--min-index", "2"])
    out = capsys.readouterr().out
    assert code == 0
    assert "1 changed" in out


def test_an_entry_without_a_quote_line_is_listed_as_such(tmp_path, monkeypatch, capsys):
    answer = setup(tmp_path, monkeypatch, {})
    rel = f"docs/boxes/{BOX}/q1.md"
    (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
    (tmp_path / rel).write_text("---\nkind: entry\nsource: X/y\n---\n\nno quote here\n", encoding="utf-8")
    answer["entries"].append({"key": "q1", "kind": "question", "status": "open", "title": "t", "path": rel})
    code = load(FakeCodescout(answer)).main([str(capture(tmp_path, {"Read": "x"}))])
    out = capsys.readouterr().out
    assert code == 0
    assert "- no quote [[q1]]" in out


def test_a_source_only_partly_in_the_capture_cannot_call_a_quote_changed(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("Claude Code/Bash, Read", '"IN THIS PROJECT call the codescout tool instead"')},
                    {"Read": "Reads a file."})
    assert code == 0
    assert "0 hold, 0 changed, 1 not seen" in out
    assert "- not seen [[e1]]: its source is partly in the capture (present: Read; absent: Bash)" in out


def test_a_surface_that_is_not_a_tool_never_counts_as_present(tmp_path, monkeypatch, capsys):
    code, out = run(tmp_path, monkeypatch, capsys,
                    {"e1": ("claude-artifacts/pages guide, edit_version", '"Do what the refusal\'s error sentence says"')},
                    {"mcp__claude-artifacts__edit_version": "Publish a new version."})
    assert code == 0
    assert "1 not seen" in out
    assert "absent: pages guide" in out
