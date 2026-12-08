"""The analyze-usage skill's overview (A) and sessions (F) queries leave door rows out.

The door (`codescout call`) writes `call:<tool>` rows into `tool_calls`. A query that counts them with
the MCP calls raises the total, lowers the error rate and adds a session that never made an MCP call.
The tests take the SQL out of `.claude/skills/analyze-usage/SKILL.md` itself and run it against a
scratch database, so a copy of the query cannot drift from the text agents read.
"""
import re
import sqlite3
from pathlib import Path

SKILL = Path(__file__).resolve().parents[1] / ".claude" / "skills" / "analyze-usage" / "SKILL.md"


def query_after(heading):
    text = SKILL.read_text()
    match = re.search(re.escape(heading) + r".*?```sql\n(.*?)```", text, re.DOTALL)
    assert match, f"no sql block after {heading!r} in {SKILL}"
    return match.group(1)


def database(tmp_path, rows):
    conn = sqlite3.connect(tmp_path / "usage.db")
    conn.execute(
        "create table tool_calls (id integer primary key, tool_name text not null, called_at text not null, "
        "outcome text not null default 'success', session_id text, latency_ms integer default 1, "
        "error_msg text, overflowed integer default 0)"
    )
    conn.executemany(
        "insert into tool_calls (tool_name, called_at, outcome, session_id) values (?, ?, ?, ?)", rows
    )
    conn.commit()
    return conn


MIXED = [
    ("symbols", "2026-11-18 10:00:00", "success", "s1"),
    ("symbols", "2026-11-18 11:00:00", "error", "s1"),
    ("call:doc", "2026-11-19 10:00:00", "success", "s2"),
    ("call:read_file", "2026-11-20 10:00:00", "success", "s3"),
    ("call:read_file", "2026-11-20 11:00:00", "error", "s3"),
    ("call:box", "2026-11-20 12:00:00", "error", "s4"),
    ("call:py", "2026-11-20 13:00:00", "success", "s5"),
    ("native:Read", "2026-11-21 10:00:00", "success", "native-6"),
    ("native:Edit", "2026-11-21 11:00:00", "success", "native-7"),
]


def test_the_overview_counts_mcp_calls_and_reports_every_door_row_apart(tmp_path):
    conn = database(tmp_path, MIXED)
    row = conn.execute(query_after("**A. Overview**")).fetchone()
    names = [c[0] for c in conn.execute(query_after("**A. Overview**")).description]
    result = dict(zip(names, row))
    assert result == {
        "total_calls": 2,
        "errors": 1,
        "recoverable": 0,
        "from_date": "2026-11-18",
        "to_date": "2026-11-18",
        "sessions": 1,
        "door_calls": 5,
        "native_calls": 2,
    }


def test_a_database_of_door_rows_alone_has_no_mcp_calls(tmp_path):
    conn = database(tmp_path, [r for r in MIXED if r[0].startswith("call:")])
    cur = conn.execute(query_after("**A. Overview**"))
    result = dict(zip([c[0] for c in cur.description], cur.fetchone()))
    assert result["total_calls"] == 0
    assert result["door_calls"] == 5
    assert result["sessions"] == 0
    assert result["errors"] == 0
    assert result["recoverable"] == 0
    assert result["from_date"] is None


def test_the_sessions_query_lists_only_sessions_with_mcp_calls(tmp_path):
    conn = database(tmp_path, MIXED)
    rows = conn.execute(query_after("**F. Sessions**")).fetchall()
    assert rows == [("s1", 2, 1, "symbols")]
