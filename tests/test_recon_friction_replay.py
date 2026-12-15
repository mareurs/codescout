"""The recon-friction replay (scripts/evals/recon-friction-replay): candidates from the recon box, labels, the lexical
baseline and the score of a replay of search_by_description."""
import importlib.util
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATH = Path(os.environ.get("RECON_REPLAY_PATH") or ROOT / "scripts" / "evals" / "recon-friction-replay" / "replay.py")


def load():
    spec = importlib.util.spec_from_file_location("recon_friction_replay", PATH)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod  # @dataclass reads sys.modules[cls.__module__]
    spec.loader.exec_module(mod)
    return mod


def entry(kind, key_session, body):
    return (
        "---\nkind: entry\nstatus: open\ntitle: t\ncreated: 2026-11-24\n"
        f"entry_kind: {kind}\nlog:\n- '2026-11-24 open created codescout:{key_session}'\n---\n\n{body}\n"
    )


UUID = "72b5fd28-6ef7-470e-a187-fd7e23bdd49d"


def test_candidates_keep_only_frictions_with_a_cited_path(tmp_path):
    (tmp_path / "2026-11-24-a.md").write_text(entry("friction", UUID, "the plan said X but `src/a.rs` held Y"))
    (tmp_path / "2026-11-24-b.md").write_text(entry("friction", UUID, "no path in this one"))
    (tmp_path / "2026-11-24-c.md").write_text(entry("win", UUID, "a win about `src/c.rs`"))
    got = load().candidates(tmp_path)
    assert [c.key for c in got] == ["2026-11-24-a"]
    assert got[0].cited_paths == ["src/a.rs"]


def test_cited_path_accepts_a_line_suffix(tmp_path):
    (tmp_path / "2026-11-24-a.md").write_text(
        entry("friction", UUID, "see `src/cli/boxes/write/rewrite.rs:420` and `tests/t.py:7`, not `README.md`")
    )
    got = load().candidates(tmp_path)
    assert got[0].cited_paths == ["src/cli/boxes/write/rewrite.rs", "tests/t.py"]


def test_session_id_is_read_from_the_log_line(tmp_path):
    (tmp_path / "2026-11-24-a.md").write_text(entry("friction", UUID, "`src/a.rs`"))
    assert load().candidates(tmp_path)[0].session_id == UUID


def test_self_named_true_when_a_truth_basename_or_stem_is_in_the_query():
    m = load()
    truth = ["src/embed/ast_chunker.rs"]
    assert m.self_named("ast_chunker splits files", truth) is True
    assert m.self_named("the file ast_chunker.rs splits files", truth) is True
    assert m.self_named("chunks follow the syntax tree", truth) is False


def write_labels(path, rows):
    import json
    path.write_text(json.dumps(rows))


def test_labels_inside_the_repo_are_refused(tmp_path):
    import pytest
    m = load()
    repo = tmp_path / "repo"
    repo.mkdir()
    f = repo / "labels.json"
    write_labels(f, [{"key": "k", "query": "q", "truth": ["a.rs"]}])
    with pytest.raises(ValueError, match="inside"):
        m.load_labels(f, repo)


def test_load_labels_recomputes_self_named_and_rejects_empty_truth(tmp_path):
    import pytest
    m = load()
    repo = tmp_path / "repo"
    repo.mkdir()
    out = tmp_path / "out"
    out.mkdir()
    f = out / "labels.json"
    write_labels(f, [{"key": "k", "query": "ast_chunker splits", "truth": ["src/ast_chunker.rs"], "self_named": False}])
    assert m.load_labels(f, repo)[0]["self_named"] is True
    write_labels(f, [{"key": "k", "query": "q", "truth": []}])
    with pytest.raises(ValueError, match="truth"):
        m.load_labels(f, repo)


def test_register_prints_the_sha256_of_the_file_bytes(tmp_path):
    import hashlib
    m = load()
    repo = tmp_path / "repo"
    repo.mkdir()
    f = tmp_path / "labels.json"
    f.write_bytes(b"[]")
    assert m.register(f, repo) == hashlib.sha256(b"[]").hexdigest()


def test_tokens_take_backticked_words_and_long_words():
    m = load()
    assert m.lexical_tokens("the `Foo` rewrite of parser, and `Foo` again") == ["foo", "rewrite", "parser"]


def test_lexical_hits_lists_files_with_any_token(tmp_path):
    import subprocess
    m = load()
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    (tmp_path / "a.txt").write_text("An Alpha beta\n")
    (tmp_path / "b.txt").write_text("gamma\n")
    (tmp_path / "c.txt").write_text("nothing\n")
    subprocess.run(["git", "-C", str(tmp_path), "add", "."], check=True)
    assert m.lexical_hits(tmp_path, ["alpha"]) == {"a.txt"}
    assert m.lexical_hits(tmp_path, ["alpha", "gamma"]) == {"a.txt", "b.txt"}
    assert m.lexical_hits(tmp_path, []) == set()


def test_wilson_5_of_20():
    lo, hi = load().wilson(5, 20)
    assert abs(lo - 0.112) < 0.001 and abs(hi - 0.469) < 0.001


def test_wilson_zero_n_is_0_1():
    assert load().wilson(0, 0) == (0.0, 1.0)


def repo_with(tmp_path, files):
    import subprocess
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    for name, text in files.items():
        p = tmp_path / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    subprocess.run(["git", "-C", str(tmp_path), "add", "."], check=True)
    return tmp_path


def label(key, query, truth, named=False):
    return {"key": key, "query": query, "truth": truth, "self_named": named}


def test_a_missing_truth_file_is_dropped_not_missed(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"here.rs": "x"})
    rows = m.score([label("k", "some query", ["gone.rs"])], root, lambda q: ["here.rs"])
    assert rows[0]["dropped"] is True and rows[0]["rank"] is None and rows[0]["win"] is False
    s = m.summarize(rows)
    assert s["n"] == 0 and s["dropped"] == 1


def test_win_means_truth_in_top_n_and_not_in_lexical_hits(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"t.rs": "unrelated text", "u.rs": "chunks follow syntax"})
    q = "chunks follow syntax"
    rows = m.score([label("w", q, ["t.rs"]), label("l", q, ["u.rs"])], root, lambda _q: ["x.rs", "t.rs", "u.rs"])
    by = {r["key"]: r for r in rows}
    assert by["w"]["rank"] == 2 and by["w"]["lexical_found"] is False and by["w"]["win"] is True
    assert by["l"]["lexical_found"] is True and by["l"]["win"] is False


def test_self_named_win_is_counted_apart(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"t.rs": "unrelated"})
    rows = m.score([label("s", "about zzzzzz", ["t.rs"], named=True),
                    label("r", "about zzzzzz", ["t.rs"], named=False)], root, lambda _q: ["t.rs"])
    s = m.summarize(rows)
    assert s["wins"] == 2 and s["self_wins"] == 1 and s["wins_excl_self"] == 1 and s["hit_at_top"] == 2


def test_first_truth_file_sets_the_rank_and_rank_beyond_top_is_no_win(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"a.rs": "x", "b.rs": "x"})
    hits = ["p", "q", "r", "s", "t", "u", "a.rs"]
    two = m.score([label("two", "zzzzzz", ["a.rs", "b.rs"])], root, lambda _q: ["z", "b.rs", "a.rs"])
    far = m.score([label("far", "zzzzzz", ["a.rs"])], root, lambda _q: hits, top=5)
    assert two[0]["rank"] == 2
    assert far[0]["rank"] == 7 and far[0]["win"] is False


def run_cli(*args):
    import subprocess
    return subprocess.run([sys.executable, "-I", str(PATH), *map(str, args)], capture_output=True, text=True)


def test_cli_candidates_prints_one_json_line_per_candidate(tmp_path):
    import json
    (tmp_path / "2026-11-24-a.md").write_text(entry("friction", UUID, "the plan was wrong about `src/a.rs:3`"))
    (tmp_path / "2026-11-24-b.md").write_text(entry("friction", UUID, "no path"))
    out = run_cli("candidates", tmp_path)
    assert out.returncode == 0, out.stderr
    lines = [json.loads(x) for x in out.stdout.splitlines()]
    assert [(r["key"], r["session_id"], r["cited_paths"]) for r in lines] == [("2026-11-24-a", UUID, ["src/a.rs"])]


def test_run_refuses_labels_inside_the_repo(tmp_path):
    repo = tmp_path / "repo"
    repo.mkdir()
    f = repo / "labels.json"
    write_labels(f, [{"key": "k", "query": "q", "truth": ["a.rs"]}])
    out = run_cli("run", f, "--root", tmp_path, "--repo", repo)
    assert out.returncode != 0 and "inside" in out.stderr


def test_search_reads_paths_from_a_buffer_envelope():
    import json
    m = load()
    client = m.Mcp.__new__(m.Mcp)
    answers = iter([
        {"content": [{"text": json.dumps({"output_id": "@tool_x", "summary": "10 results", "hint": "h"})}]},
        {"content": [{"text": '12 lines\n\n[\n  "a.rs",\n  "b.rs"\n]'}]},
    ])
    client.call_raw = lambda method, params: next(answers)
    assert client.search("q", None, 10) == ["a.rs", "b.rs"]


# --- the fix pass after the whole-branch review -----------------------------------------------------------


def test_self_named_ignores_a_generic_stem_and_a_stem_inside_a_longer_word():
    m = load()
    assert m.self_named("never indexed by the doctor", ["src/tools/semantic/index.rs"]) is False
    assert m.self_named("the write verb", ["src/cli/boxes/write/write.rs"]) is False
    assert m.self_named("update the readme", ["src/librarian/tools/update.rs", "src/cli/boxes/readme.rs"]) is False


def test_self_named_accepts_a_basename_and_a_compound_stem_as_whole_words():
    m = load()
    assert m.self_named("see rewrite.rs for it", ["src/cli/boxes/write/rewrite.rs"]) is True
    assert m.self_named("the ast_chunker splits", ["src/embed/ast_chunker.rs"]) is True
    assert m.self_named("the ast_chunkers splits", ["src/embed/ast_chunker.rs"]) is False


def test_run_refuses_labels_inside_the_searched_root(tmp_path):
    repo = tmp_path / "repo"
    repo.mkdir()
    root = tmp_path / "checkout"
    root.mkdir()
    f = root / "labels.json"
    write_labels(f, [{"key": "k", "query": "q", "truth": ["a.rs"]}])
    out = run_cli("run", f, "--root", root, "--repo", repo)
    assert out.returncode != 0 and "inside" in out.stderr


def test_rows_keep_the_result_paths_and_a_file_rank_that_skips_repeats(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"a.rs": "x", "b.rs": "x"})
    hits = ["z.rs", "z.rs", "z.rs", "b.rs"]
    row = m.score([label("k", "zzzzzz", ["b.rs"])], root, lambda _q: hits)[0]
    assert row["rank"] == 4 and row["file_rank"] == 2 and row["paths"] == hits


def test_hit_boundary_is_inclusive_of_top(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"a.rs": "x"})
    five = ["p", "q", "r", "s", "a.rs"]
    six = ["p", "q", "r", "s", "t", "a.rs"]
    assert m.score([label("k", "zzzzzz", ["a.rs"])], root, lambda _q: five, top=5)[0]["hit"] is True
    assert m.score([label("k", "zzzzzz", ["a.rs"])], root, lambda _q: six, top=5)[0]["hit"] is False


def test_a_self_named_hit_that_lexical_finds_is_not_a_self_win(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"a.rs": "contains zzzzzz"})
    row = m.score([label("k", "zzzzzz", ["a.rs"], named=True)], root, lambda _q: ["a.rs"])[0]
    assert row["hit"] is True and row["win"] is False and row["self_win"] is False


def test_a_label_with_one_truth_file_left_is_scored_not_dropped(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"here.rs": "x"})
    row = m.score([label("k", "zzzzzz", ["gone.rs", "here.rs"])], root, lambda _q: ["here.rs"])[0]
    assert row["dropped"] is False and row["rank"] == 1


def test_lexical_found_when_any_truth_file_is_among_the_lexical_hits(tmp_path):
    m = load()
    root = repo_with(tmp_path, {"a.rs": "contains zzzzzz", "b.rs": "nothing"})
    row = m.score([label("k", "zzzzzz", ["a.rs", "b.rs"])], root, lambda _q: ["b.rs"])[0]
    assert row["lexical_found"] is True


def test_labels_path_equal_to_the_repo_root_is_refused(tmp_path):
    import pytest
    with pytest.raises(ValueError, match="inside"):
        load().register(tmp_path, tmp_path)


def test_buffer_read_passes_the_buffer_handle_and_the_json_path():
    import json
    m = load()
    client = m.Mcp.__new__(m.Mcp)
    seen = []
    answers = iter([
        {"content": [{"text": json.dumps({"output_id": "@tool_x", "summary": "s", "hint": "h"})}]},
        {"content": [{"text": '1 lines\n\n["a.rs"]'}]},
    ])

    def fake(method, params):
        seen.append(params)
        return next(answers)

    client.call_raw = fake
    client.search("q", None, 10)
    assert seen[1]["name"] == "read_file"
    assert seen[1]["arguments"] == {"path": "@tool_x", "json_path": "$.results[*].file_path"}


def test_close_terminates_and_waits_for_the_child():
    m = load()
    calls = []

    class Child:
        def terminate(self):
            calls.append("terminate")

        def wait(self, timeout=None):
            calls.append("wait")

    client = m.Mcp.__new__(m.Mcp)
    client.p = Child()
    client.close()
    assert calls == ["terminate", "wait"]


# --- the struggle count: navigation calls between the first touch of a cited file and the filing ------------


def transcript(tmp_path, calls):
    import json
    f = tmp_path / "s.jsonl"
    with f.open("w") as fh:
        for name, inp in calls:
            fh.write(json.dumps({"message": {"content": [{"type": "tool_use", "name": name, "input": inp}]}}) + "\n")
        fh.write("not json at all\n")
    return f


FILING = ("Bash", {"command": "codescout box recon add --kind friction --title t"})


def test_struggle_counts_calls_from_the_first_cited_path_to_the_filing(tmp_path):
    m = load()
    f = transcript(tmp_path, [
        ("Grep", {"pattern": "early"}),
        ("Read", {"file_path": "/repo/src/a.rs"}),
        ("Grep", {"pattern": "x"}),
        ("mcp__codescout__search_by_description", {"query": "q"}),
        FILING,
        ("Grep", {"pattern": "after"}),
    ])
    got = m.struggle(f, ["src/a.rs"])
    assert got["start_found"] is True and got["filed"] is True
    assert got["counts"] == {"read": 1, "grep": 1, "semantic": 1}
    assert got["window_calls"] == 3


def test_the_old_semantic_search_name_counts_as_semantic(tmp_path):
    m = load()
    f = transcript(tmp_path, [("Read", {"file_path": "src/a.rs"}), ("mcp__codescout__semantic_search", {"query": "q"}), FILING])
    assert m.struggle(f, ["src/a.rs"])["counts"]["semantic"] == 1


def test_classify_call_reads_shell_grep_and_cat():
    m = load()
    assert m.classify_call("Bash", {"command": "git grep -n foo"}) == "grep"
    assert m.classify_call("mcp__codescout__run_command", {"command": "rg foo src"}) == "grep"
    assert m.classify_call("Bash", {"command": "cat src/a.rs"}) == "read"
    assert m.classify_call("Bash", {"command": "ls"}) == "other"
    assert m.classify_call("mcp__codescout__symbols", {"path": "src/a.rs"}) == "symbols"


def test_struggle_reports_no_start_and_no_filing(tmp_path):
    m = load()
    f = transcript(tmp_path, [("Grep", {"pattern": "x"})])
    got = m.struggle(f, ["src/a.rs"])
    assert got["start_found"] is False and got["filed"] is False and got["counts"] == {}


def test_cli_struggle_reads_one_transcript_per_candidate_and_sums(tmp_path):
    import json
    recon = tmp_path / "recon"
    recon.mkdir()
    (recon / "2026-11-24-a.md").write_text(entry("friction", UUID, "wrong about `src/a.rs`"))
    tdir = tmp_path / "t"
    tdir.mkdir()
    transcript(tdir, [("Read", {"file_path": "src/a.rs"}), ("Grep", {"pattern": "x"}), FILING])
    (tdir / "s.jsonl").rename(tdir / f"{UUID}.jsonl")
    out = run_cli("struggle", recon, "--transcripts", str(tdir / "{sid}.jsonl"))
    assert out.returncode == 0, out.stderr
    got = json.loads(out.stdout)
    assert got["sessions"] == 1 and got["totals"] == {"read": 1, "grep": 1}
    assert got["rows"][0]["key"] == "2026-11-24-a" and got["rows"][0]["window_calls"] == 2
