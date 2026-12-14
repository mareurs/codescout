"""The recon-friction replay (scripts/evals/recon-friction-replay): candidates from the recon box, labels, the lexical
baseline and the score of a replay of search_by_description."""
import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATH = ROOT / "scripts" / "evals" / "recon-friction-replay" / "replay.py"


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
