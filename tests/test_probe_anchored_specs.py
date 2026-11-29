"""The anchored-specs probe counts deliveries and follow-ups as its docstring says.

Each case seeds a `usage.db` with only the columns the probe reads. The positive controls keep a
zero from meaning "the predicate matches nothing": a row of another engine, another session and a
late follow-up are in the data and must not count.
"""

import importlib.util
import json
import os
import sqlite3
import stat
import tempfile
import unittest
import unittest.mock
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SPEC = "docs/superpowers/specs/s.md"


def _load():
    spec = importlib.util.spec_from_file_location(
        "probe_anchored_specs", REPO / "scripts" / "probe_anchored_specs.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


probe = _load()


def _db():
    conn = sqlite3.connect(":memory:")
    conn.execute(
        "CREATE TABLE tool_calls (id INTEGER PRIMARY KEY AUTOINCREMENT, tool_name TEXT, "
        "called_at TEXT, session_id TEXT, input_json TEXT, deliveries_json TEXT)"
    )
    return conn


def _row(conn, at, tool, session, inp=None, deliveries=None):
    conn.execute(
        "INSERT INTO tool_calls (tool_name, called_at, session_id, input_json, deliveries_json) "
        "VALUES (?,?,?,?,?)",
        (tool, at, session, json.dumps(inp) if inp else None,
         json.dumps(deliveries) if deliveries is not None else None),
    )


def _delivery(engine, key):
    return [{"engine": engine, "ledger_keys": [key], "blocks": [], "hint": False}]


SINCE = probe._parse_time("2026-11-01 00:00:00")


class DeliveriesAndFollowUps(unittest.TestCase):
    def test_each_kind_is_counted_and_a_box_key_or_other_engine_is_not(self):
        c = _db()
        _row(c, "2026-11-10 10:00:00.000", "read_file", "s1",
             deliveries=_delivery("anchored-entries", f"anchored:{SPEC}"))
        _row(c, "2026-11-10 10:01:00.000", "read_file", "s1",
             deliveries=_delivery("anchored-entries", "anchored:knowledge/adr/x"))
        _row(c, "2026-11-10 10:02:00.000", "read_file", "s1",
             deliveries=_delivery("stale-anchors", f"stale-anchors:{SPEC}|abc"))
        _row(c, "2026-11-10 10:03:00.000", "edit_file", "s1",
             deliveries=_delivery("anchor-teach", f"anchor-teach:{SPEC}"))
        _row(c, "2026-11-10 10:04:00.000", "read_file", "s1",
             deliveries=_delivery("operator-rules", "op:OP-1"))
        got = probe.follow_up_report(c, SINCE, 7)
        self.assertEqual(
            {k: got[k]["delivered"] for k in ("push", "stale", "teach")},
            {"push": 1, "stale": 1, "teach": 1},
        )

    def test_a_delivery_before_since_is_not_counted(self):
        c = _db()
        _row(c, "2026-10-01 10:00:00.000", "edit_file", "s1",
             deliveries=_delivery("anchor-teach", f"anchor-teach:{SPEC}"))
        self.assertEqual(probe.follow_up_report(c, SINCE, 7)["teach"]["delivered"], 0)

    def test_a_stale_delivery_is_followed_by_an_edit_or_an_anchors_command_of_its_session(self):
        c = _db()
        key = f"stale-anchors:{SPEC}|abc"
        for session in ("edits", "reaffirms", "other", "late", "alone"):
            _row(c, "2026-11-10 10:00:00.000", "read_file", session,
                 deliveries=_delivery("stale-anchors", key))
        _row(c, "2026-11-10 11:00:00.000", "edit_file", "edits", {"path": SPEC})
        _row(c, "2026-11-10 11:00:00.000", "run_command", "reaffirms",
             {"command": f"codescout anchors {SPEC} --reaffirm"})
        _row(c, "2026-11-10 11:00:00.000", "edit_file", "someone-else", {"path": SPEC})
        _row(c, "2026-11-30 11:00:00.000", "edit_file", "late", {"path": SPEC})
        _row(c, "2026-11-10 11:00:00.000", "edit_file", "alone", {"path": "docs/other.md"})
        got = probe.follow_up_report(c, SINCE, 7)["stale"]
        self.assertEqual((got["delivered"], got["followed"]), (5, 2))

    def test_a_teach_delivery_is_followed_only_by_an_anchors_command(self):
        c = _db()
        for session in ("edit-only", "anchors"):
            _row(c, "2026-11-10 10:00:00.000", "edit_file", session,
                 deliveries=_delivery("anchor-teach", f"anchor-teach:{SPEC}"))
        _row(c, "2026-11-10 11:00:00.000", "edit_file", "edit-only", {"path": SPEC})
        _row(c, "2026-11-10 11:00:00.000", "run_command", "anchors",
             {"command": f"codescout anchors {SPEC} --anchor src/a.rs#f"})
        got = probe.follow_up_report(c, SINCE, 7)["teach"]
        self.assertEqual((got["delivered"], got["followed"]), (2, 1))

    def test_an_absolute_path_of_the_document_is_still_the_document(self):
        c = _db()
        _row(c, "2026-11-10 10:00:00.000", "read_file", "s1",
             deliveries=_delivery("stale-anchors", f"stale-anchors:{SPEC}|abc"))
        _row(c, "2026-11-10 11:00:00.000", "edit_file", "s1", {"path": f"/repo/{SPEC}"})
        self.assertEqual(probe.follow_up_report(c, SINCE, 7)["stale"]["followed"], 1)

    def test_a_row_without_a_session_is_never_followed(self):
        c = _db()
        _row(c, "2026-11-10 10:00:00.000", "read_file", None,
             deliveries=_delivery("stale-anchors", f"stale-anchors:{SPEC}|abc"))
        _row(c, "2026-11-10 11:00:00.000", "edit_file", None, {"path": SPEC})
        got = probe.follow_up_report(c, SINCE, 7)["stale"]
        self.assertEqual((got["delivered"], got["followed"]), (1, 0))


class WarnedCommits(unittest.TestCase):
    """`warned_commits` replays the gate over the commits of the window."""

    def _repo(self, tmp):
        import subprocess

        def git(*a, **env):
            e = dict(os.environ, **env)
            subprocess.run(["git", "-C", tmp, "-c", "user.name=t", "-c", "user.email=t@t", *a],
                           check=True, capture_output=True, env=e)

        git("init", "-q")
        shas = []
        for i, (rel, day) in enumerate([
            ("src/a.rs", "2026-11-10T10:00:00"),
            ("src/b.rs", "2026-11-11T10:00:00"),
            ("docs/superpowers/specs/s.md", "2026-11-13T10:00:00"),
            ("src/c.rs", "2026-11-25T10:00:00"),
        ]):
            p = Path(tmp, rel)
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(f"x{i}\n")
            git("add", "-A")
            git("commit", "-q", "-m", f"c{i}", GIT_AUTHOR_DATE=day + "+00:00",
                GIT_COMMITTER_DATE=day + "+00:00")
            shas.append(subprocess_out(tmp, "rev-parse", "HEAD"))
        return shas

    def _fake(self, tmp, warned_shas):
        """A binary that warns of the commits in `warned_shas` about the spec."""
        fake = Path(tmp, "fake-codescout")
        cases = "".join(f"  *{s}*) echo '{body}';;\n" for s in warned_shas
                        for body in [json.dumps({"warnings": [{"doc": "docs/superpowers/specs/s.md", "target": "src/b.rs#f", "why": "w"}]})])
        fake.write_text(f"#!/bin/sh\ncase \"$*\" in\n{cases}  *) echo '{{\"warnings\": []}}';;\nesac\nexit 0\n")
        fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
        return str(fake)

    def test_a_warned_commit_is_counted_and_amended_when_its_spec_changes_in_the_window(self):
        with tempfile.TemporaryDirectory() as tmp:
            shas = self._repo(tmp)
            binary = self._fake(tmp, [shas[1], shas[3]])
            got = probe.warned_commits(Path(tmp), binary, probe._parse_time("2026-11-01 00:00:00"), 7)
            # c1 is warned and the spec changes in c2, two days later: amended.
            # c3 is warned and nothing touches the spec after it: not amended.
            self.assertEqual(got, {"commits": 4, "warned": 2, "amended": 1})

    def test_a_commit_before_since_is_not_scanned(self):
        with tempfile.TemporaryDirectory() as tmp:
            shas = self._repo(tmp)
            binary = self._fake(tmp, [shas[1]])
            got = probe.warned_commits(Path(tmp), binary, probe._parse_time("2026-11-12 00:00:00"), 7)
            self.assertEqual(got, {"commits": 2, "warned": 0, "amended": 0})

    def test_a_missing_binary_is_not_measured_not_zero(self):
        with tempfile.TemporaryDirectory() as tmp:
            self._repo(tmp)
            self.assertIsNone(
                probe.warned_commits(Path(tmp), "/no/such/codescout", probe._parse_time("2026-11-01 00:00:00"), 7))


def subprocess_out(tmp, *args):
    import subprocess

    return subprocess.run(["git", "-C", tmp, *args], capture_output=True, text=True, check=True).stdout.strip()



class ShareAndRoot(unittest.TestCase):
    def _repo(self, tmp):
        import subprocess

        def git(*a):
            subprocess.run(["git", "-C", tmp, "-c", "user.name=t", "-c", "user.email=t@t", *a],
                           check=True, capture_output=True)

        git("init", "-q")
        for rel in ("docs/superpowers/specs/a.md", "docs/superpowers/specs/b.md",
                    "docs/superpowers/plans/.hidden/c.md", "docs/superpowers/specs/old.md"):
            p = Path(tmp, rel)
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text("x\n")
        git("add", "-A")
        git("commit", "-q", "-m", "init")

    def test_the_share_asks_the_binary_and_skips_ended_and_hidden_documents(self):
        with tempfile.TemporaryDirectory() as tmp:
            self._repo(tmp)
            fake = Path(tmp, "fake-codescout")
            fake.write_text(
                "#!/bin/sh\n"
                'case "$2" in\n'
                '  *a.md) echo \'{"live": true, "anchors": [{"target": "x"}]}\';;\n'
                '  *b.md) echo \'{"live": true, "anchors": []}\';;\n'
                '  *) echo \'{"live": false, "anchors": []}\';;\n'
                "esac\n"
            )
            fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
            got = probe.share_anchored(Path(tmp), str(fake))
            self.assertEqual(
                got,
                {"specs": {"live": 2, "anchored": 1}, "plans": {"live": 0, "anchored": 0}},
            )

    def test_a_missing_binary_is_not_measured_not_zero(self):
        with tempfile.TemporaryDirectory() as tmp:
            self._repo(tmp)
            self.assertIsNone(probe.share_anchored(Path(tmp), "/no/such/codescout"))

    def test_the_root_comes_from_the_environment_not_from_the_file(self):
        with unittest.mock.patch.dict(os.environ, {"CODESCOUT_PROJECT": "/some/where"}):
            self.assertEqual(probe._repo_root(), Path("/some/where"))


if __name__ == "__main__":
    unittest.main()
