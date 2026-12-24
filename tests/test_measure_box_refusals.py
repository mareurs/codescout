"""Tests for `scripts/measure_box_refusals.py` (Dec 26 FR-19 and Dec 27 `default_kind` reads)."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "measure_box_refusals.py"


def load_module():
    spec = importlib.util.spec_from_file_location("measure_box_refusals_under_test", SCRIPT)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def create_usage_db(root: Path) -> Path:
    cs = root / ".codescout"
    cs.mkdir(parents=True, exist_ok=True)
    db_path = cs / "usage.db"
    conn = sqlite3.connect(db_path)
    conn.execute(
        """
        CREATE TABLE tool_calls (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tool_name TEXT NOT NULL,
            called_at TEXT NOT NULL,
            outcome TEXT NOT NULL,
            input_json TEXT,
            output_json TEXT,
            error_msg TEXT,
            cc_session_id TEXT,
            client_name TEXT
        )
        """
    )
    conn.commit()
    conn.close()
    return db_path


def add_row(
    db_path: Path,
    *,
    tool_name: str = "call:box",
    called_at: str = "2026-12-23 12:00:00.000",
    outcome: str = "success",
    input_obj: dict | None = None,
    output_obj: dict | None = None,
    error_msg: str | None = None,
    cc_session_id: str | None = "sess-1",
    client_name: str | None = "door:claude-code",
) -> None:
    conn = sqlite3.connect(db_path)
    conn.execute(
        """
        INSERT INTO tool_calls
            (tool_name, called_at, outcome, input_json, output_json, error_msg, cc_session_id, client_name)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
        """,
        (
            tool_name,
            called_at,
            outcome,
            json.dumps(input_obj) if input_obj is not None else None,
            json.dumps(output_obj) if output_obj is not None else None,
            error_msg,
            cc_session_id,
            client_name,
        ),
    )
    conn.commit()
    conn.close()


class MeasureBoxRefusalsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.mod = load_module()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.work = Path(self.tmp.name)

    def test_isolates_external_poller_null_session_hook_and_live_probe_rows(self):
        proj_a = self.work / "proj-a"
        proj_b = self.work / "proj-b"
        db_a = create_usage_db(proj_a)
        db_b = create_usage_db(proj_b)

        # Real agent grammar refusals across all 6 classes (including new FR-19 text-form messages).
        agent_errors = [
            ("exit code 2: NOT DONE — `--text` has no source", "sess-1"),
            ("exit code 2: NOT DONE — `note.md` could be a file or the text itself", "sess-1/sub-1"),
            ("exit code 2: NOT DONE — box quality/bugs has no verb \"done\"", "sess-2"),
            ("exit code 2: NOT DONE — `done` is not a status that box `residuals` declares", "sess-2"),
            ("exit code 2: NOT DONE — `revisit_by` is not a key of an entry", "sess-3"),
            ("exit code 2: NOT DONE — no entry kind was given, and box `runtime` declares 8", "sess-3"),
            ("exit code 2: NOT DONE — `--bogus` is not a flag of `add`", "sess-4"),
        ]
        for err, sid in agent_errors:
            add_row(
                db_a,
                outcome="error",
                input_obj={"key": "runtime/residuals", "verb": "add", "args": []},
                error_msg=err,
                cc_session_id=sid,
                client_name="door:claude-code",
            )

        # Agent repair success row (post-b8a00cb65 with `output_json.notes`).
        add_row(
            db_a,
            outcome="success",
            input_obj={"key": "quality/bugs", "verb": "close", "args": ["b1"]},
            output_obj={"preview": "b1", "truncated": False, "notes": ["read `done` as `fixed`"]},
            cc_session_id="sess-1",
            client_name="door:agy",
        )

        # Second project: same root session `sess-1` triggers `text-form` -> sessions_summed_per_project
        # increments per project while distinct_root_sessions deduplicates across projects.
        add_row(
            db_b,
            outcome="error",
            input_obj={"key": "quality/bugs", "verb": "close", "args": []},
            error_msg="exit code 2: NOT DONE — `--text` needs a field and a source",
            cc_session_id="sess-1",
            client_name="door",
        )

        # Noise rows that MUST be isolated and excluded from agent totals and refusal classes:
        # 1. Null-session automated poller rows (even if one failed with a grammar refusal).
        for _ in range(25):
            add_row(
                db_a,
                outcome="success",
                input_obj={"key": "runtime/work-streams", "verb": "list", "args": []},
                cc_session_id=None,
                client_name="door",
            )
        add_row(
            db_a,
            outcome="error",
            input_obj={"key": "runtime/work-streams", "verb": "done", "args": []},
            error_msg="exit code 2: NOT DONE — box has no verb \"done\"",
            cc_session_id=None,
            client_name="ext-poller",
        )
        # 2. Explicit external client row even when an ambient `cc_session_id` leaked into its env.
        add_row(
            db_a,
            outcome="error",
            input_obj={"key": "runtime/work-streams", "verb": "done", "args": []},
            error_msg="exit code 2: NOT DONE — box has no verb \"done\"",
            cc_session_id="sess-leaked",
            client_name="ext-poller",
        )
        # 3. Companion hook row (`input_json.caller = "hook"` and `door:hook`).
        add_row(
            db_a,
            outcome="success",
            input_obj={"key": None, "verb": "open", "args": [], "caller": "hook"},
            cc_session_id="sess-1",
            client_name="door:hook",
        )
        # 4. Live-probe row.
        add_row(
            db_a,
            outcome="error",
            input_obj={"key": "runtime", "verb": "add", "args": ["live probe of grammar"]},
            error_msg="exit code 2: NOT DONE — no entry kind was given",
            cc_session_id="sess-1",
            client_name="door:claude-code",
        )

        # 5. Non-`"hook"` `CODESCOUT_CALLER` (`door:cron`) or `door:poller` label with an ambient
        # session id must ALSO be isolated (not misclassified as a native `door:<harness>` agent).
        add_row(
            db_a,
            outcome="error",
            input_obj={"key": "runtime/work-streams", "verb": "done", "args": []},
            error_msg="exit code 2: NOT DONE — box has no verb \"done\"",
            cc_session_id="sess-1",
            client_name="door:poller",
        )
        add_row(
            db_a,
            outcome="error",
            input_obj={"key": "runtime/work-streams", "verb": "done", "args": []},
            error_msg="exit code 2: NOT DONE — box has no verb \"done\"",
            cc_session_id="sess-1",
            client_name="door:caller:claude-code",
        )

        # Informational non-repair `note:` lines (`find` multi-word search fallback, multi-pair
        # `--old/--new`) must NOT inflate `calls_with_repair_notes`.
        add_row(
            db_a,
            outcome="success",
            input_obj={"key": "knowledge/adr", "verb": "find", "args": ["two words"]},
            output_obj={
                "preview": "0 of 38 live entries",
                "truncated": False,
                "notes": [
                    'no entry searched holds "two words" as one text; searched for the entries that hold every word of it'
                ],
            },
            cc_session_id="sess-1",
            client_name="door:claude-code",
        )

        # MCP `memory(box=...)` status-word refusal check.
        add_row(
            db_a,
            tool_name="memory",
            outcome="recoverable_error",
            input_obj={"box": "residuals", "action": "close", "status": "done"},
            error_msg="`done` is not a status that box `residuals` declares",
            cc_session_id="sess-1",
            client_name="claude-code",
        )
        add_row(
            db_b,
            tool_name="memory",
            outcome="success",
            input_obj={"box": "residuals", "action": "list"},
            cc_session_id="sess-2",
            client_name="claude-code",
        )

        rep = self.mod.measure_databases([db_a, db_b], since="2026-12-19 00:00:00")
        self.assertEqual(
            rep["excluded"],
            {
                "live_probe": 1,
                "external_client": 3,
                "excluded_client": 0,
                "hook_caller": 2,
                "null_session": 25,
                "excluded_session": 0,
                "by_client": {
                    "door": 25,
                    "ext-poller": 2,
                    "door:hook": 1,
                    "door:poller": 1,
                    "door:caller:claude-code": 1,
                },
            },
        )
        fr = rep["fr19"]
        self.assertEqual(fr["total_box_calls"], 10)
        self.assertEqual(fr["failed_box_calls"], 8)
        self.assertEqual(fr["grammar_refusals"], 8)
        by_cls = {c["class"]: c for c in fr["classes"]}
        self.assertEqual(by_cls["text-form"]["calls"], 3)
        # In proj_a: `sess-1` and `sess-1/sub-1` (2 distinct cc_session_ids) + in proj_b: `sess-1` (1) = 3;
        # distinct_root_sessions across all projects = 1 (`sess-1`).
        self.assertEqual(by_cls["text-form"]["sessions_summed_per_project"], 3)
        self.assertEqual(by_cls["text-form"]["distinct_root_sessions"], 1)
        for single in ("no-such-verb", "status-word", "not-a-key", "kind-missing", "not-a-flag"):
            self.assertEqual(by_cls[single]["calls"], 1, single)

        self.assertEqual(fr["repairs"]["calls_with_repair_notes"], 1)
        self.assertEqual(fr["repairs"]["informational_notes"], 1)
        self.assertEqual(
            fr["mcp_memory_box"],
            {
                "calls": 2,
                "status_word_refusals": 1,
                "projects_with_status_word_refusals": 1,
                "by_project": {str(proj_a.resolve()): 1},
            },
        )

        # `--all-callers` includes the null-session, external-client, and hook rows (still dropping live_probe).
        raw_rep = self.mod.measure_databases(
            [db_a, db_b], since="2026-12-19 00:00:00", agents_only=False
        )
        self.assertEqual(raw_rep["fr19"]["total_box_calls"], 10 + 25 + 3 + 2)

    def test_default_kind_counts_filed_notes_refusals_and_excludes_scratch_adds(self):
        proj = self.work / "proj-dk"
        db = create_usage_db(proj)

        # 1. Filed under `default_kind` (carries `note: no kind was given; filed as ...`).
        add_row(
            db,
            outcome="success",
            input_obj={"key": "runtime/residuals", "verb": "add", "args": ["--title", "T1"]},
            output_obj={
                "preview": "2026-12-23-t1",
                "truncated": False,
                "notes": [
                    "no kind was given; filed as `residual`, the `default_kind` of box `residuals`; `--kind` names another"
                ],
            },
            cc_session_id="sess-a",
        )
        # 2. Still refused (`no entry kind was given`) in a multi-kind ledger with no `default_kind`.
        add_row(
            db,
            outcome="error",
            input_obj={"key": None, "verb": "add", "args": ["--title", "T2"]},
            error_msg="exit code 2: NOT DONE — no entry kind was given, and box `runtime` declares 8 entry kinds",
            cc_session_id="sess-b",
        )
        # 3. Explicit `--kind` in args.
        add_row(
            db,
            outcome="success",
            input_obj={"key": None, "verb": "add", "args": ["--kind", "note", "--title", "T3"]},
            output_obj={"preview": "2026-12-23-t3", "truncated": False},
            cc_session_id="sess-a",
        )
        # 4. Explicit inline JSON `entry_kind` in args.
        add_row(
            db,
            outcome="success",
            input_obj={
                "key": "runtime/residuals",
                "verb": "add",
                "args": ['{"entry_kind":"finding","title":"T4","body":"b"}'],
            },
            output_obj={"preview": "2026-12-23-t4", "truncated": False},
            cc_session_id="sess-a",
        )
        # 5. Single-kind collection `add` without `--kind` (succeeds with `output_json` and no note).
        add_row(
            db,
            outcome="success",
            input_obj={"key": "quality/bugs", "verb": "add", "args": ["--title", "Bug 1"]},
            output_obj={"preview": "2026-12-23-bug-1", "truncated": False},
            cc_session_id="sess-c",
        )
        # 6. Pre-`output_json` (`output_json IS NULL`) kindless-args `add` success from Dec 21.
        add_row(
            db,
            called_at="2026-12-21 10:00:00.000",
            outcome="success",
            input_obj={"key": "runtime/residuals", "verb": "add", "args": ["--title", "Old"]},
            output_obj=None,
            cc_session_id="sess-c",
        )
        # 7. `scratch add` (must NOT enter collection `default_kind` counts).
        add_row(
            db,
            outcome="error",
            input_obj={"key": "scratch", "verb": "add", "args": ["--title", "S"], "tag": "scratchpad"},
            error_msg="exit code 2: NOT DONE — no entry kind was given",
            cc_session_id="sess-a",
        )
        # 8. >1,000-char truncated inline JSON `add` (`door::capped_args` appends `…`) carrying `"kind"`.
        truncated_arg = '{"title":"Long","kind":"residual","body":"' + ("x" * 1000) + "…"
        add_row(
            db,
            outcome="success",
            input_obj={"key": "runtime/residuals", "verb": "add", "args": [truncated_arg]},
            output_obj={"preview": "2026-12-23-long", "truncated": False},
            cc_session_id="sess-a",
        )
        # 9. Older `--json` `box add` where `notes` lived only inside JSON `preview`.
        json_stdout_preview = json.dumps(
            {
                "done": True,
                "key": "2026-12-23-json-dk",
                "notes": [
                    "no kind was given; filed as `residual`, the `default_kind` of box `residuals`; `--kind` names another"
                ],
            }
        )
        add_row(
            db,
            outcome="success",
            input_obj={"key": "runtime/residuals", "verb": "add", "args": ["--title", "JsonDk"]},
            output_obj={"preview": json_stdout_preview, "truncated": False},
            cc_session_id="sess-a",
        )

        rep = self.mod.measure_databases([db], since="2026-12-20 20:26:00")
        dk = rep["default_kind"]
        self.assertEqual(dk["collection_adds"], 8)
        self.assertEqual(dk["scratch_adds_excluded"], 1)
        self.assertEqual(dk["explicit_kind_in_args"], 3)
        self.assertEqual(dk["kindless_in_args"], 5)
        self.assertEqual(dk["filed_via_default_kind"], 2)
        self.assertEqual(dk["filed_by_box"], {"runtime/residuals": 2})
        self.assertEqual(dk["refused_no_entry_kind"], 1)
        self.assertEqual(dk["refused_by_box"], {"<root>": 1})
        self.assertEqual(dk["kindless_succeeded_single_kind_or_stdin"], 1)
        self.assertEqual(dk["kindless_succeeded_without_output_json"], 1)

    def test_cli_discovers_work_dir_deduplicates_symlinks_and_emits_json(self):
        proj = self.work / "repo-one"
        db = create_usage_db(proj)
        add_row(
            db,
            outcome="success",
            input_obj={"key": "quality/bugs", "verb": "list", "args": []},
            output_obj={"preview": "ok", "truncated": False},
            cc_session_id="sess-1",
        )
        # Symlinked worktree `.codescout/usage.db` pointing at the main DB must not double-count.
        wt_cs = self.work / "repo-one-wt" / ".codescout"
        wt_cs.mkdir(parents=True)
        (wt_cs / "usage.db").symlink_to(db)

        res = subprocess.run(
            [
                sys.executable,
                "-I",
                str(SCRIPT),
                "--work-dir",
                str(self.work),
                "--since",
                "2026-12-19",
                "--json",
            ],
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertEqual(res.returncode, 0, res.stderr)
        data = json.loads(res.stdout)
        self.assertEqual(data["projects_scanned"], 1)
        self.assertEqual(data["fr19"]["total_box_calls"], 1)

        bad = subprocess.run(
            [sys.executable, "-I", str(SCRIPT), "--db", str(db), "--since", "not-a-date"],
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertNotEqual(bad.returncode, 0)

        self.assertEqual(
            self.mod.redact_text("box secretproj/residuals: 5", ["secretproj"]),
            "box <private>/residuals: 5",
        )


if __name__ == "__main__":
    unittest.main()
