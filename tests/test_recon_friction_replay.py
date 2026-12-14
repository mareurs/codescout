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
