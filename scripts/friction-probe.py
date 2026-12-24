#!/usr/bin/env python3
"""Friction probe over a codescout `.codescout/usage.db`.

Answers, without needing transcripts:

  1. err_family COVERAGE by tool  — where does the taxonomy exist, where is it absent?
  2. IMMEDIATE-REPEAT rate        — TU-7's discriminator: did the same error fire again
                                    straight after? TU-7 (2026-08-15) established this,
                                    not raw frequency, as the signal that separates a
                                    teaching guard from a blocking one.
  3. CONSECUTIVE-ERROR RUNS       — the `S-A` candidate detector: errors with no
                                    intervening success in the same session.
  4. NULL population detail       — what an err_family classification pass would cover.

WHAT THE PREDICATES LITERALLY COUNT (read before quoting a number):

  * "error"      = `outcome = 'error'` or `outcome = 'recoverable_error'` (exactly these two;
                   unknown outcomes are not errors). RecoverableErrors ARE counted here;
                   they are NOT visible as `is_error` in transcripts, by design.
  * "signature"  = `err_family` when non-NULL, else `tool_name + ':' + first 60 chars of
                   error_msg`. The fallback is a PROXY for "same error" and can split one
                   cause across variants (or merge two causes with a shared prefix).
                   Rows using the fallback are reported separately so the proxy is never
                   silently mixed into a family-keyed count.
  * "session"    = `session_id` by DEFAULT (per-PROCESS, always correct), NOT
                   `cc_session_id` (per-conversation, and wrong on ~31% of rows — see
                   docs/issues/2026-08-20-telemetry-session-id-frozen-while-the-ledger-
                   re-keys-per-call.md). `--session-key cc` re-runs on the broken key so
                   the drift between them can be measured rather than assumed.
  * ordering     = `id` (INTEGER PRIMARY KEY AUTOINCREMENT = insertion order). Note
                   `called_at` carries `.SSS` since 2026-09-20 and no longer ties on
                   every burst, but it is still the COMPLETION instant — `started_at`
                   is the call's start. Neither `id` nor `called_at` orders by issue
                   time; `started_at` does, and is NULL before that migration.
  * the corpus   = whatever survives the 30-day retention sweep in `write_record`. Any
                   count here is a floor on all-time, never a total.
  * the rows     = MCP server rows by default. `call:<tool>` rows (`codescout call`, the door) and
                   `native:<Tool>` rows (`codescout box at`) are
                   left out of those counts: see MCP_ROWS. `--rows door` reads the door rows on their own
                   terms, per unit (`call:box/<key>/<verb>`), with a class from the exit code, nested
                   helper calls left out and the conversation as the key: see DOOR_ROWS and
                   `tests/test_friction_probe_door.py`. `--adoption` lists who uses each unit.

CALIBRATION: `--calibrate` compares this probe's immediate-repeat rates against the
figures TU-7 published on 2026-08-15 for the families it measured. A ratio near 1 on the
overlap licenses trusting the rest; a large one localises a defect in THIS script.
TU-7's corpus was 13 projects merged, this one is codescout-only, so exact agreement is
not expected — the check is for order-of-magnitude agreement and correct ORDERING.

Usage:
    python3 scripts/friction-probe.py [--db PATH] [--days N] [--session-key sid|cc]
                                      [--calibrate] [--null-detail] [--json]
                                      [--rows mcp|door] [--unit PREFIX] [--include-nested]
                                      [--client NAME] [--exclude-client NAME] [--agents-only]
                                      [--split-at TS] [--adoption [--exclude-session ID] [--since TS]]
"""

from __future__ import annotations

import argparse
import heapq
import itertools
import json
import re
import sqlite3
import sys
from collections import defaultdict
from pathlib import Path

ERROR_OUTCOMES = ("error", "recoverable_error")

# `codescout call` (the door) writes its rows under `call:<tool>`, with a session_id of its own
# per process (`door-<pid>`), `client_name = 'door'` (older builds: none), and the CLI's build in `codescout_sha`. This probe
# measures MCP server friction, so those rows stay out of every population below: counted in, a
# door call would be a session of one (no repeat, no run), a `door` client, and a build/process
# of its own. A door-only view is a different question. The `native:<Tool>` rows of `codescout box
# at` (a native Read/Edit/Write, session `native-<pid>`, client `native`) stay out for the same
# reasons.
MCP_ROWS = "tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%'"

# The door view (`--rows door`) is the other population: the `call:<tool>` rows. They are measured
# on their own terms. The unit replaces the tool name (a verb or a script is the thing a person
# fixes), the session key is the conversation (`cc_session_id`, since `door-<pid>` is one process
# for one call), and a row that a verb's own helper call wrote inside the verb's run is nested and
# left out by default (see `mark_nested`).
DOOR_ROWS = "tool_name LIKE 'call:%'"

# Said in every door report: the one thing about the session key that was not checked.
DOOR_SESSION_NOTE = (
    "The session key of the door view is cc_session_id (one per conversation; session_id of a "
    "door row is one process for one call). Its accuracy on door rows is not measured: on MCP "
    "rows it is wrong for about 31% of calls."
)

DEFAULT_DB = Path(".codescout/usage.db")

# TU-7, docs/trackers/archive/2026-08-15-tool-usage-investigation.md, measured 2026-08-15 over a
# 13-project merged corpus. Used only as a calibration reference on the overlap.
TU7_IMMEDIATE_REPEAT = {
    "il3_pipe_to_trimmer": 0.03,
    "il1_read_overlaps_symbol": 0.14,
    "edit_stale_match": 0.02,
    "write_scope_denied": 0.26,
}


def door_unit(tool_name: str, input_json: str | None) -> str:
    """The thing a person fixes, for a door row: `call:box/<key>/<verb>`, `call:py/<script>` or
    `call:doc/<action>`. A root verb (no key) has `-` for the key. A row whose input is missing or
    not an object with the fields the unit needs keeps its plain `tool_name`.
    """
    try:
        data = json.loads(input_json) if input_json else None
    except ValueError:
        data = None
    if not isinstance(data, dict):
        return tool_name
    if tool_name == "call:box" and isinstance(data.get("verb"), str):
        return f"call:box/{data.get('key') or '-'}/{data['verb']}"
    if tool_name == "call:py" and isinstance(data.get("script"), str):
        return f"call:py/{data['script']}"
    if tool_name == "call:doc" and isinstance(data.get("action"), str):
        return f"call:doc/{data['action']}"
    return tool_name


def door_class(outcome: str, error_msg: str | None, exit: int | None = None) -> str:
    """`ok`, `refusal`, `failure` or `other` for a door row.

    The class comes from the process exit the recorder stored in `command_exit`, when the row has
    one (a build with commit fd85f5206 writes it for `codescout box` and `codescout py` runs): 2 is
    a refusal (the box contract: refused, nothing written), any other value is a failure. A row with
    no exit (an older build, or a `codescout call` row, which stores none) takes the exit from the
    text the recorder stored, `exit code N`, with or without a colon. `NOT DONE` is never a marker:
    most refusals carry no `NOT DONE` in the stored text (13 of 82 on 2026-11-23). An error with no
    exit anywhere is a failure. An outcome that is neither success nor an error (`pending_ack`) is
    `other`, and the outcome wins over the exit: an error row with exit 0 is a failure.
    """
    if outcome == "success":
        return "ok"
    if outcome not in ERROR_OUTCOMES:
        return "other"
    if exit is None:
        found = re.match(r"exit code (\d+)(?::|$)", error_msg or "")
        exit = int(found.group(1)) if found else None
    return "refusal" if exit == 2 else "failure"


def door_message(error_msg: str | None, root: str | None) -> str:
    """The error text without its `exit code N: ` prefix and with the project path as `<project>`,
    so that two refusals of one cause have one signature."""
    text = re.sub(r"^exit code \d+(?:: ?|$)", "", error_msg or "")
    return text.replace(root, "<project>") if root else text
def door_group(row) -> str:
    """The group of the door view's repeat and recovery tables: the unit and the class of the
    error. Door errors carry no `err_family`, so without this every one would fold into one row.
    """
    return f"{row['unit']} [{row['cls']}]"


def mark_nested(rows: list[dict]) -> int:
    """Set `row["nested"]` on every row and return how many are nested.

    A verb that calls the core through its helper writes a row for each such call, inside the
    verb's own run (`edit` 08:51:46.518-.647 inside `provenance` 08:51:44.052-.671). A row is
    nested when its `[started_at, called_at]` interval lies inside another row's interval of the
    same conversation (`skey`). A row with no `started_at` has an unknown interval: it is never
    nested and never a parent. Identical intervals are not nested.

    KNOWN FALSE POSITIVE: a sibling call of the same conversation that lies inside a longer door
    call (two parallel `codescout` commands) is marked nested too. A shared endpoint counts as
    inside; only identical intervals do not.
    """
    for row in rows:
        row["nested"] = False
    by_conversation: dict = defaultdict(list)
    for row in rows:
        if row.get("started_at"):
            by_conversation[row["skey"]].append(row)
    for group in by_conversation.values():
        group.sort(key=lambda r: r["called_at"], reverse=True)
        group.sort(key=lambda r: r["started_at"])  # stable: equal starts keep the latest end first
        furthest = None
        for (_, called), same in itertools.groupby(
                group, key=lambda r: (r["started_at"], r["called_at"])):
            same = list(same)
            if furthest is not None and furthest >= called:
                for row in same:
                    row["nested"] = True
            furthest = called if furthest is None else max(furthest, called)
    return sum(1 for row in rows if row["nested"])





AGENT_DOOR_CLIENTS = frozenset({"door", "door:claude-code", "door:codex", "door:agy"})


def is_agent_door_row(row: dict) -> bool:
    """Whether a door row belongs to an interactive agent session rather than a hook, a terminal
    user without a harness session, or an external consumer / polling loop."""
    if row.get("no_conv") or not str(row.get("skey") or "").strip():
        return False
    if row.get("caller"):
        return False
    client = row.get("client")
    return client is None or client in AGENT_DOOR_CLIENTS


def load_rows(db: Path, days: int | None, session_key: str, rows: str = "mcp",
              include_nested: bool = False, unit: str | None = None,
              clients: set[str] | None = None, exclude_clients: set[str] | None = None,
              agents_only: bool = False):
    """The rows the analyses take: `id, tool_name, called_at, outcome, err_family, error_msg, skey`.

    `rows="door"` reads the `call:<tool>` rows instead and normalises them: `tool_name` becomes the
    unit (`door_unit`), the key is the conversation (`cc_session_id`, else `session_id`; the
    `session_key` argument does not apply), `error_msg` loses its exit prefix and the project path,
    and each row gets `unit`, `cls` (`door_class`), `started_at`, `client`, `caller` and `nested`.
    Nested rows are left out unless `include_nested`; `unit`, `clients`, `exclude_clients` and
    `agents_only` filter the door rows after nesting is decided.
    """
    if rows == "door":
        return _load_door_rows(db, days, include_nested, unit, clients, exclude_clients,
                               agents_only)
    key_col = "session_id" if session_key == "sid" else "cc_session_id"
    where = f"WHERE {MCP_ROWS}"
    params: list = []
    if days is not None:
        where += " AND called_at >= datetime('now', ?)"
        params.append(f"-{days} days")
    sql = f"""
        SELECT id, tool_name, called_at, outcome, err_family, error_msg, {key_col} AS skey
        FROM tool_calls {where} ORDER BY id
    """
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        return [dict(r) for r in conn.execute(sql, params)]
    finally:
        conn.close()


def _load_door_rows(db: Path, days: int | None, include_nested: bool, unit: str | None,
                    clients: set[str] | None = None, exclude_clients: set[str] | None = None,
                    agents_only: bool = False):
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        have = {r[1] for r in conn.execute("PRAGMA table_info(tool_calls)")}
        optional = [c if c in have else f"NULL AS {c}"
                    for c in ("started_at", "input_json", "cc_session_id", "codescout_sha", "codescout_dirty",
                              "command_exit", "client_name")]
        where = f"WHERE {DOOR_ROWS}"
        params: list = []
        if days is not None:
            where += " AND called_at >= datetime('now', ?)"
            params.append(f"-{days} days")
        sql = (f"SELECT id, tool_name, called_at, outcome, err_family, error_msg, session_id, "
               f"{', '.join(optional)} FROM tool_calls {where} ORDER BY id")
        raw = [dict(r) for r in conn.execute(sql, params)]
    finally:
        conn.close()
    # `.codescout/usage.db` lives in the project root; its path is what `<project>` replaces.
    root = str(db.resolve().parent.parent) if db.resolve().parent.name == ".codescout" else None
    out = []
    for r in raw:
        name = door_unit(r["tool_name"], r["input_json"])
        caller = None
        if r["input_json"]:
            try:
                parsed_input = json.loads(r["input_json"])
                if isinstance(parsed_input, dict) and isinstance(parsed_input.get("caller"), str):
                    caller = parsed_input["caller"]
            except ValueError:
                pass
        cc = r["cc_session_id"] if r["cc_session_id"] else None
        out.append({
            "id": r["id"], "tool_name": name, "unit": name, "called_at": r["called_at"],
            "started_at": r["started_at"], "outcome": r["outcome"], "err_family": r["err_family"],
            "cls": door_class(r["outcome"], r["error_msg"], r["command_exit"]),
            "error_msg": door_message(r["error_msg"], root),
            "skey": cc or r["session_id"], "no_conv": cc is None,
            "sha": r["codescout_sha"], "dirty": bool(r["codescout_dirty"]), "process": r["session_id"],
            "client": r["client_name"], "caller": caller,
        })
    filtered = [
        r for r in out
        if (not clients or (r["client"] or "<null>") in clients or r["client"] in clients)
        and (not exclude_clients or (r["client"] not in exclude_clients and (r["client"] or "<null>") not in exclude_clients))
        and (not agents_only or is_agent_door_row(r))
    ]
    mark_nested(filtered)
    return [
        r for r in filtered
        if (include_nested or not r["nested"])
        and (unit is None or r["unit"].startswith(unit))
    ]


def signature(row) -> tuple[str, bool]:
    """Return (signature, used_message_fallback)."""
    if row["err_family"]:
        return row["err_family"], False
    msg = (row["error_msg"] or "")[:60]
    return f"{row['tool_name']}:{msg}", True


def coverage_by_tool(rows):
    agg = defaultdict(lambda: {"errs": 0, "null": 0})
    for r in rows:
        if r["outcome"] not in ERROR_OUTCOMES:
            continue
        a = agg[r["tool_name"]]
        a["errs"] += 1
        if r["err_family"] is None:
            a["null"] += 1
    out = []
    for tool, a in agg.items():
        out.append(
            {
                "tool": tool,
                "errors": a["errs"],
                "unclassified": a["null"],
                "pct_null": round(100.0 * a["null"] / a["errs"], 1) if a["errs"] else 0.0,
            }
        )
    return sorted(out, key=lambda d: (-d["pct_null"], -d["errors"]))


def sequence_by_session(rows):
    per = defaultdict(list)
    for r in rows:
        per[r["skey"] or "<none>"].append(r)
    return per


def immediate_repeat(rows, group=None):
    """For each error, is the NEXT call in the same session an error with the same signature?

    This is TU-7's "immediate repeat". It deliberately looks at the very next call, not at
    any later one: the question is whether the error text corrected the caller on its first
    reading, which a later recurrence does not answer.

    `group` names the row's group (default: its `err_family`). The door view passes a function
    that gives `<unit> [<class>]`, because door errors have no `err_family`. The "next call" is
    then the next DOOR call of the conversation: MCP calls between are not in the sequence.
    """
    per = sequence_by_session(rows)
    fam = defaultdict(lambda: {"errs": 0, "repeats": 0, "proxy": 0})
    for _skey, seq in per.items():
        for i, r in enumerate(seq):
            if r["outcome"] not in ERROR_OUTCOMES:
                continue
            sig, proxy = signature(r)
            key = group(r) if group else r["err_family"] or "<unclassified>"
            f = fam[key]
            f["errs"] += 1
            if proxy:
                f["proxy"] += 1
            if i + 1 < len(seq):
                nxt = seq[i + 1]
                if nxt["outcome"] in ERROR_OUTCOMES and signature(nxt)[0] == sig:
                    f["repeats"] += 1
    out = []
    for k, f in fam.items():
        out.append(
            {
                "err_family": k,
                "errors": f["errs"],
                "immediate_repeats": f["repeats"],
                "repeat_rate": round(f["repeats"] / f["errs"], 3) if f["errs"] else 0.0,
                "via_msg_proxy": f["proxy"],
            }
        )
    return sorted(out, key=lambda d: (-d["repeat_rate"], -d["errors"]))


def calls_to_recovery(rows, cap: int = 25, group=None):
    """Per family: how many calls after an error until the next SUCCESS in that session?

    This is a DIFFERENT question from immediate_repeat, and the two genuinely disagree —
    which is the point of measuring both:

      * immediate_repeat asks "did the message teach on first read?" (a property of the
        error TEXT).
      * calls_to_recovery asks "how much work did getting unstuck cost?" (a property of
        the SITUATION).

    An error can teach perfectly and still be expensive: the caller understands it
    immediately, and still needs several calls to route around it. `read_markdown_
    overflow_threshold` is the worked example — 0% immediate repeat, and a transcript-based
    pass scored it as one of the highest-friction families in the corpus.

    WHAT THIS COUNTS: calls strictly between the error and the next `outcome='success'` in
    the same session, in `id` order, regardless of tool. `unrecovered` = no success
    followed within `cap` calls; those are EXCLUDED from the distance stats and reported
    separately, because folding a censored observation in as `cap` invents a number.
    A high `unrecovered` count is ambiguous by construction: "abandoned the goal" and
    "the goal was already satisfied" are indistinguishable here without transcripts.
    """
    per = sequence_by_session(rows)
    fam = defaultdict(lambda: {"dists": [], "unrecovered": 0})
    for _skey, seq in per.items():
        for i, r in enumerate(seq):
            if r["outcome"] not in ERROR_OUTCOMES:
                continue
            key = group(r) if group else r["err_family"] or "<unclassified>"
            dist = None
            for j in range(i + 1, min(i + 1 + cap, len(seq))):
                if seq[j]["outcome"] == "success":
                    dist = j - i
                    break
            if dist is None:
                fam[key]["unrecovered"] += 1
            else:
                fam[key]["dists"].append(dist)
    out = []
    for k, f in fam.items():
        d = sorted(f["dists"])
        n = len(d)
        median = d[n // 2] if n else None
        p90 = d[min(n - 1, int(n * 0.9))] if n else None
        total = n + f["unrecovered"]
        out.append(
            {
                "err_family": k,
                "errors": total,
                "recovered": n,
                "unrecovered": f["unrecovered"],
                "pct_unrecovered": round(100.0 * f["unrecovered"] / total, 1) if total else 0.0,
                "median_calls": median,
                "p90_calls": p90,
                "mean_calls": round(sum(d) / n, 2) if n else None,
            }
        )
    return sorted(out, key=lambda x: (-(x["mean_calls"] or 0), -x["errors"]))



def error_runs(rows):
    """Maximal runs of consecutive errors with no intervening success, per session.

    This is the `S-A` candidate: run length >= 2 is the firing condition.
    """
    per = sequence_by_session(rows)
    runs = []
    for skey, seq in per.items():
        cur = []
        for r in seq:
            if r["outcome"] in ERROR_OUTCOMES:
                cur.append(r)
            else:
                if len(cur) >= 1:
                    runs.append((skey, cur))
                cur = []
        if cur:
            runs.append((skey, cur))
    hist = defaultdict(int)
    for _s, run in runs:
        hist[len(run)] += 1
    fires = sum(n for ln, n in hist.items() if ln >= 2)
    errors_in_fires = sum(ln * n for ln, n in hist.items() if ln >= 2)
    total_errors = sum(ln * n for ln, n in hist.items())
    return {
        "run_length_histogram": dict(sorted(hist.items())),
        "runs_total": len(runs),
        "runs_len_ge_2": fires,
        "errors_inside_runs_ge_2": errors_in_fires,
        "errors_total": total_errors,
        "pct_errors_in_a_run": round(100.0 * errors_in_fires / total_errors, 1)
        if total_errors
        else 0.0,
        "longest_run": max(hist) if hist else 0,
    }


def null_detail(rows):
    agg = defaultdict(lambda: {"n": 0, "tool": "", "msg": ""})
    for r in rows:
        if r["outcome"] not in ERROR_OUTCOMES or r["err_family"] is not None:
            continue
        k = (r["tool_name"], (r["error_msg"] or "")[:60])
        a = agg[k]
        a["n"] += 1
        a["tool"] = r["tool_name"]
        a["msg"] = (r["error_msg"] or "")[:110]
    out = [{"count": a["n"], "tool": a["tool"], "msg": a["msg"]} for a in agg.values()]
    return sorted(out, key=lambda d: -d["count"])
def result_object(raw):
    """The `run_command` result object inside a stored `output_json`, or None.

    The stored shape is an MCP content list, `[{"type":"text","text":"<result JSON>"}]`, so the
    object is one parse deeper. A bare object is accepted as well. A text that is cut off or
    is not JSON gives None: the row is reported as unreadable, never guessed at.
    """
    try:
        obj = json.loads(raw)
        if isinstance(obj, list) and obj and isinstance(obj[0], dict) and obj[0].get("type") == "text":
            obj = json.loads(obj[0].get("text") or "")
    except (TypeError, ValueError):
        return None
    return obj if isinstance(obj, dict) else None

def command_failures(db: Path, days: int | None):
    """`run_command` calls recorded as `success` whose RESULT says the command failed.

    `outcome` records whether the tool delivered a result, not whether the command passed
    (FR-2, docs/trackers/frictions/run-command-timeouts-and-nonzero-exits-are-recorded-as-
    success.md), so the error counts above never see a failed build, a failed test or a
    timeout. The result carries `exit_code` and `timed_out`; this reads them from
    `output_json` as parsed JSON, not as a text pattern that also matches a command which
    merely prints "exit_code".

    A FLOOR, never a total. `output_json` is empty on a share of rows (FR-3), so only rows
    with a readable object are judged; `success_rows`, `with_output` and `unreadable` say how
    many were not. A failure rate is `failed / readable`, over rows that could be read.
    """
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        cols = {r[1] for r in conn.execute("PRAGMA table_info(tool_calls)")}
        if "output_json" not in cols:
            return {"available": False, "reason": "tool_calls has no output_json column"}
        where = "tool_name = 'run_command' AND outcome = 'success'"
        params: list = []
        if days is not None:
            where += " AND called_at >= datetime('now', ?)"
            params.append(f"-{days} days")
        rows = conn.execute(f"SELECT output_json FROM tool_calls WHERE {where}", params).fetchall()
        # Rows written by a build that records the result facts (`command_exit`,
        # `command_timed_out`, see the `output_bytes` migration in `src/usage/db.rs`) are read
        # from the columns: no output is needed, so a server without `--debug` is counted too.
        # NULL is "not recorded", never "passed".
        columns = None
        if {"command_exit", "command_timed_out"} <= cols:
            columns = conn.execute(
                "SELECT COUNT(*), "
                "SUM(command_exit IS NOT NULL OR command_timed_out IS NOT NULL), "
                "SUM(command_exit IS NOT NULL AND command_exit <> 0), "
                "SUM(command_timed_out = 1), "
                "SUM((command_exit IS NOT NULL AND command_exit <> 0) OR command_timed_out = 1) "
                f"FROM tool_calls WHERE {where}", params).fetchone()
        # A success row with no exit is "not recorded", and the recorder is not always the cause: a
        # background start has no exit yet, and a `pending_ack` refusal ran no command. The first
        # branch comes first because a row of a server without the columns cannot say anything.
        held_when = "WHEN command_held = 1 THEN 'pending_ack refusal' " if "command_held" in cols else ""
        causes = None
        if columns is not None and {"input_json", "output_json", "client_name", "output_bytes"} <= cols:
            causes = dict(conn.execute(
                "SELECT CASE "
                "WHEN client_name IS NULL AND output_bytes IS NULL THEN 'server without the columns (older build)' "
                # `command_held` comes before the background test: a held command that asked for
                # the background ran nothing, and it needs no stored output to be named.
                f"{held_when}"
                "WHEN CASE WHEN json_valid(input_json) THEN json_extract(input_json, '$.run_in_background') END = 1 "
                "THEN 'background start' "
                "WHEN output_json LIKE '%pending_ack%' THEN 'pending_ack refusal' "
                "WHEN COALESCE(input_json, '') = '' OR COALESCE(output_json, '') = '' "
                "THEN 'input or output not recorded' "
                "ELSE 'other' END AS why, COUNT(*) "
                f"FROM tool_calls WHERE {where} AND command_exit IS NULL AND command_timed_out IS NULL "
                "GROUP BY why", params).fetchall())
    finally:
        conn.close()

    out = {"available": True, "success_rows": len(rows), "with_output": 0, "unreadable": 0,
           "readable": 0, "nonzero_exit": 0, "timed_out": 0, "failed": 0}
    for (raw,) in rows:
        if not raw:
            continue
        out["with_output"] += 1
        obj = result_object(raw)
        if obj is None:
            out["unreadable"] += 1
            continue
        out["readable"] += 1
        code = obj.get("exit_code")
        bad_exit = isinstance(code, int) and not isinstance(code, bool) and code != 0
        timed_out = obj.get("timed_out") is True
        out["nonzero_exit"] += bad_exit
        out["timed_out"] += timed_out
        out["failed"] += bad_exit or timed_out
    out["pct_of_readable"] = (
        round(100.0 * out["failed"] / out["readable"], 1) if out["readable"] else None
    )
    if columns is not None:
        total, recorded, nonzero, timed_out, failed = (v or 0 for v in columns)
        out["from_columns"] = {
            "success_rows": total, "recorded": recorded, "nonzero_exit": nonzero,
            "timed_out": timed_out, "failed": failed,
            "pct_of_recorded": round(100.0 * failed / recorded, 1) if recorded else None,
        }
    if causes is not None:
        out["no_exit_by_cause"] = causes
    return out


def by_client(db: Path, days: int | None):
    """Calls grouped by the MCP client that made them (`tool_calls.client_name`).

    The harness decides how a server was launched, and `output_json` is written only by a
    server started with `--debug`, so a per-client split is what shows which harness leaves
    the gap (FR-3). It reads whatever names appear and assumes none: the name a client sends
    in its handshake is a fact of that client, not of this script. `<null>` is a row written by
    a build without the column, by a call that never reached the recorder, or by a refused pin.

    Per client: `calls`; `with_output` (a stored `output_json`); `with_facts` (an
    `output_bytes`, written by a build that records the result facts); and, over its
    `run_command` successes that carry a fact, `recorded` and `failed` (non-zero exit or
    timeout). `failed` is a floor over `recorded`, never over `calls`.
    """
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        cols = {r[1] for r in conn.execute("PRAGMA table_info(tool_calls)")}
        if "client_name" not in cols:
            return {"available": False, "reason": "tool_calls has no client_name column"}
        facts = {"output_bytes", "command_exit", "command_timed_out", "output_json"} <= cols
        where = MCP_ROWS
        params: list = []
        if days is not None:
            where += " AND called_at >= datetime('now', ?)"
            params.append(f"-{days} days")
        extra = (
            ", SUM(COALESCE(output_json, '') <> '')"
            ", SUM(output_bytes IS NOT NULL)"
            ", SUM(tool_name = 'run_command' AND outcome = 'success' AND "
            "(command_exit IS NOT NULL OR command_timed_out IS NOT NULL))"
            ", SUM(tool_name = 'run_command' AND outcome = 'success' AND "
            "((command_exit IS NOT NULL AND command_exit <> 0) OR command_timed_out = 1))"
            if facts else ""
        )
        rows = conn.execute(
            f"SELECT COALESCE(client_name, '<null>'), COUNT(*){extra} "
            f"FROM tool_calls WHERE {where} GROUP BY 1 ORDER BY 2 DESC, 1", params).fetchall()
    finally:
        conn.close()
    out = []
    for row in rows:
        entry = {"client": row[0], "calls": row[1]}
        if facts:
            entry.update(with_output=row[2] or 0, with_facts=row[3] or 0,
                         recorded=row[4] or 0, failed=row[5] or 0)
        out.append(entry)
    return {"available": True, "clients": out}



def calibrate(repeat_rows):
    by_fam = {r["err_family"]: r for r in repeat_rows}
    out = []
    for fam, tu7 in sorted(TU7_IMMEDIATE_REPEAT.items()):
        mine = by_fam.get(fam)
        if not mine or mine["errors"] == 0:
            out.append({"err_family": fam, "tu7": tu7, "here": None, "ratio": None,
                        "note": "absent from this corpus"})
            continue
        here = mine["repeat_rate"]
        ratio = round(here / tu7, 2) if tu7 else None
        out.append({"err_family": fam, "tu7": tu7, "here": here,
                    "n_here": mine["errors"], "ratio": ratio})
    return out


def compare_split(db: Path, cut: str, clean_only: bool, rows: str = "mcp",
                  unit: str | None = None, include_nested: bool = False,
                  clients: set[str] | None = None, exclude_clients: set[str] | None = None,
                  agents_only: bool = False):
    """Before/after comparison across a cutoff, with the three confounds handled explicitly.

    A raw before/after error rate over this corpus is NOT interpretable, for three reasons
    that were all measured on 2026-08-20 and are all still live:

      1. WORKLOAD MIX. The tool mix shifts with the kind of work being done. Across a
         2026-08-18 22:30 cutoff, `run_command` went 34.8% -> 48.9% of calls while
         `symbols` (-4.8pp), `edit_code` (-3.5pp), `read_file` (-3.3pp) and `grep` (-2.7pp)
         all fell -- analysis work displacing Rust development. Since per-tool error rates
         differ by an order of magnitude (`grep` 0.31%, `edit_code` 6.91%), the aggregate
         moves without any behaviour changing. Handled here by DIRECT STANDARDISATION:
         the after-period's per-tool rates are re-weighted to the before-period's mix.
         `mix_coverage` reports how much of the before mix had any after data at all --
         a low value means the adjustment is extrapolating and should not be trusted.

      2. BUILD IDENTITY. `codescout_sha` is recorded per call and builds run CONCURRENTLY
         (two sessions on different binaries at the same wall-clock time), so a time split
         mixes builds and a build split mixes time. Worse, `codescout_dirty` marks calls
         served by a locally-modified binary: 4% of calls before the cutoff vs 22% after.
         `clean_only=True` drops those, which is the closer-to-like-for-like comparison.

      3. RECONNECTS. Each `/mcp` reconnect respawns the server, minting a new `session_id`.
         The 24h after that cutoff held 15 distinct builds across 23 processes -- "after"
         is not one condition, it is fifteen. Nothing here can fix that; it is reported so
         the reader can see how blended the arm is.

    And even with all three handled, the answer is usually POWER. Report `n_needed` before
    reporting a delta: at a ~3.9% baseline, detecting a 0.86pp change needs ~8,000 calls
    per arm, and a 24h window held 1,740 clean ones.
    """
    if rows == "door":
        return _door_split(db, cut, clean_only, unit, include_nested, clients, exclude_clients,
                           agents_only)
    key = f"{MCP_ROWS} AND (codescout_dirty IS NULL OR codescout_dirty=0)" if clean_only else MCP_ROWS

    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row

    def side(op):
        return {
            r["tool_name"]: (r["n"], r["e"])
            for r in conn.execute(
                f"SELECT tool_name, COUNT(*) n, SUM(outcome IN ('error', 'recoverable_error')) e FROM tool_calls "
                f"WHERE called_at {op} ? AND {key} GROUP BY tool_name",
                (cut,),
            )
        }

    def blend(op):
        # Filtered to the SAME population the rates describe, so builds/procs cannot be
        # read as belonging to a different set of calls than the ones measured.
        # `dirty_excluded` reports what `clean_only` dropped, since that count is the
        # reason the filter exists and is otherwise invisible once it is applied.
        r = conn.execute(
            f"SELECT COUNT(DISTINCT codescout_sha) builds, COUNT(DISTINCT session_id) procs, "
            f"COUNT(*) calls FROM tool_calls WHERE called_at {op} ? AND {key}",
            (cut,),
        ).fetchone()
        d = conn.execute(
            f"SELECT COUNT(*) n FROM tool_calls WHERE called_at {op} ? AND {MCP_ROWS} AND codescout_dirty=1",
            (cut,),
        ).fetchone()
        out = dict(r)
        out["dirty_excluded"] = d["n"] if clean_only else 0
        out["dirty_in_arm"] = 0 if clean_only else d["n"]
        return out

    try:
        b, a = side("<"), side(">=")
        blend_b, blend_a = blend("<"), blend(">=")
    finally:
        conn.close()

    return split_stats(b, a, blend_b, blend_a, cut, clean_only)

def split_stats(b, a, blend_b, blend_a, cut: str, clean_only: bool) -> dict:
    """The arithmetic of `compare_split`, on counts: effect, noise, power and the per-tool table.

    `b` and `a` map a tool (or a door unit) to `(calls, errors)` before and after the cutoff;
    `blend_b` and `blend_a` are the build, process and dirty-call counts of the two arms.
    """
    NB = sum(n for n, _ in b.values())
    EB = sum(e for _, e in b.values())
    NA = sum(n for n, _ in a.values())
    EA = sum(e for _, e in a.values())
    if not NB or not NA:
        return {"error": "one side of the split is empty"}

    num = sum((b[t][0] / NB) * (a[t][1] / a[t][0]) for t in b if t in a and a[t][0] > 0)
    cov = sum(b[t][0] / NB for t in b if t in a and a[t][0] > 0)
    adj = (num / cov) if cov else None

    p = EB / NB
    delta = (p - adj) if adj is not None else None
    n_needed = (
        2 * ((1.96 + 0.84) ** 2) * p * (1 - p) / (delta**2)
        if delta and delta != 0
        else None
    )

    per_tool = []
    for t in sorted(set(b) | set(a), key=lambda x: -b.get(x, (0, 0))[0]):
        nb, eb = b.get(t, (0, 0))
        na, ea = a.get(t, (0, 0))
        if nb + na < 40:
            continue
        per_tool.append(
            {
                "tool": t,
                "n_before": nb,
                "rate_before": round(100 * eb / nb, 2) if nb else None,
                "n_after": na,
                "rate_after": round(100 * ea / na, 2) if na else None,
                "underpowered": na < 100,
            }
        )

    return {
        "cutoff": cut,
        "clean_builds_only": clean_only,
        "before": {"calls": NB, "errors": EB, "rate": round(100 * p, 2)},
        "after": {
            "calls": NA,
            "errors": EA,
            "rate_crude": round(100 * EA / NA, 2),
            "rate_mix_adjusted": round(100 * adj, 2) if adj is not None else None,
            "mix_coverage": round(100 * cov, 1),
        },
        "effect_pp": round(100 * delta, 2) if delta is not None else None,
        "poisson_noise_pp": round(100 * (EA**0.5) / NA, 2) if EA else None,
        "sigma": round(delta / ((EA**0.5) / NA), 2) if EA and delta else None,
        "calls_needed_per_arm_80pct": round(n_needed) if n_needed else None,
        "shortfall_x": round(n_needed / NA, 1) if n_needed else None,
        "arm_blend": {"before": blend_b, "after": blend_a},
        "per_tool": per_tool,
    }



def _door_split(db: Path, cut: str, clean_only: bool, unit: str | None, include_nested: bool,
                clients: set[str] | None = None, exclude_clients: set[str] | None = None,
                agents_only: bool = False) -> dict:
    """`compare_split` over the door rows: the unit is the tool, the arms are `called_at` against
    the cutoff, and a nested row is in neither arm unless `include_nested`.
    """
    rows = load_rows(db, None, "sid", rows="door", include_nested=include_nested, unit=unit,
                     clients=clients, exclude_clients=exclude_clients, agents_only=agents_only)
    arms = {"before": [], "after": []}
    for r in rows:
        arms["before" if r["called_at"] < cut else "after"].append(r)

    def counts(arm):
        out: dict = {}
        for r in arm:
            n, e = out.get(r["tool_name"], (0, 0))
            out[r["tool_name"]] = (n + 1, e + (r["outcome"] in ERROR_OUTCOMES))
        return out

    def blend(arm):
        kept = [r for r in arm if not (clean_only and r["dirty"])]
        dirty = sum(1 for r in arm if r["dirty"])
        return {
            "builds": len({r["sha"] for r in kept if r["sha"]}),
            "procs": len({r["process"] for r in kept}),
            "calls": len(kept),
            "dirty_excluded": dirty if clean_only else 0,
            "dirty_in_arm": 0 if clean_only else dirty,
        }

    def usable(arm):
        return [r for r in arm if not (clean_only and r["dirty"])]

    result = split_stats(counts(usable(arms["before"])), counts(usable(arms["after"])),
                         blend(arms["before"]), blend(arms["after"]), cut, clean_only)
    if "error" not in result:
        # `errors` above is refusal + failure. A fix that turns crashes into refusals leaves it
        # unchanged, so the classes are reported apart.
        result["class_split"] = {
            side: {cls: sum(1 for r in usable(arms[side]) if r["cls"] == cls)
                   for cls in ("ok", "refusal", "failure", "other")}
            for side in ("before", "after")}
    return result


def door_clients(rows) -> list[dict]:
    """Door rows grouped by `client_name`: calls, distinct conversations and no-conversation rows."""
    agg: dict = {}
    for r in rows:
        label = r.get("client") or "<null>"
        a = agg.setdefault(label, {"client": label, "calls": 0, "no_conversation": 0, "_seen": set()})
        a["calls"] += 1
        if r["no_conv"]:
            a["no_conversation"] += 1
        else:
            a["_seen"].add(r["skey"])
    out = []
    for a in sorted(agg.values(), key=lambda x: (-x["calls"], x["client"])):
        seen = a.pop("_seen")
        out.append({"client": a["client"], "calls": a["calls"], "sessions": len(seen),
                    "no_conversation": a["no_conversation"]})
    return out


_SESSION_ENV_OVERRIDE = re.compile(
    r"\b(?:CLAUDE_CODE_SESSION_ID|CODEX_SESSION_ID|ANTIGRAVITY_CONVERSATION_ID)\s*="
)


def verify_door_session_key(
    db: Path,
    days: int | None = None,
    clients: set[str] | None = None,
    exclude_clients: set[str] | None = None,
) -> dict:
    """Compare `cc_session_id` on door rows against enclosing MCP `run_command` parent intervals.

    A door process (`codescout box`, `codescout call`, `codescout doc`, `codescout py`) started from
    an MCP `run_command` call has `[started_at, called_at]` inside the parent `run_command`'s
    interval. Commands that explicitly override a session variable in the shell (for example a test
    invocation setting `CLAUDE_CODE_SESSION_ID=...`) are excluded and counted apart, and non-agent
    door rows (`caller`, `door:hook*`, or external `client_name`) are skipped.
    """
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        have = {r[1] for r in conn.execute("PRAGMA table_info(tool_calls)")}
        needed = {"started_at", "cc_session_id", "input_json"}
        if not needed <= have:
            return {"available": False, "reason": "tool_calls lacks started_at/cc_session_id/input_json"}
        client_col = "client_name" if "client_name" in have else "NULL AS client_name"
        where = (
            "started_at IS NOT NULL AND cc_session_id IS NOT NULL AND cc_session_id <> '' "
            "AND (tool_name LIKE 'call:%' OR (tool_name = 'run_command' AND input_json LIKE '%codescout%'))"
        )
        params: list = []
        if days is not None:
            where += " AND called_at >= datetime('now', ?)"
            params.append(f"-{days} days")
        raw = [dict(r) for r in conn.execute(
            f"SELECT id, tool_name, started_at, called_at, cc_session_id, input_json, {client_col} "
            f"FROM tool_calls WHERE {where} ORDER BY started_at, id",
            params,
        )]
    finally:
        conn.close()

    def root_sid(sid: str) -> str:
        return sid.split("/", 1)[0]

    parents = []
    override_parents = []
    doors = []
    for r in raw:
        if r["tool_name"] == "run_command":
            cmd_text = ""
            if r["input_json"]:
                try:
                    parsed = json.loads(r["input_json"])
                    if isinstance(parsed, dict) and isinstance(parsed.get("command"), str):
                        cmd_text = parsed["command"]
                except ValueError:
                    pass
            if _SESSION_ENV_OVERRIDE.search(cmd_text):
                override_parents.append(r)
            else:
                parents.append(r)
        else:
            cname = r["client_name"]
            if cname is not None and cname not in AGENT_DOOR_CLIENTS:
                continue
            if clients and (cname or "<null>") not in clients and cname not in clients:
                continue
            if exclude_clients and (cname in exclude_clients or (cname or "<null>") in exclude_clients):
                continue
            if r["input_json"]:
                try:
                    parsed = json.loads(r["input_json"])
                    if isinstance(parsed, dict) and parsed.get("caller"):
                        continue
                except ValueError:
                    pass
            doors.append(r)

    active: list[tuple[str, int, str, bool]] = []
    all_parents = [(p, False) for p in parents] + [(p, True) for p in override_parents]
    all_parents.sort(key=lambda item: (item[0]["started_at"], item[0]["id"]))
    p_idx = 0
    sole_parent = exact_agree = root_agree = multi_parent = multi_root_agree = 0
    no_mcp_parent = env_override_excluded = 0

    for d in doors:
        d_start = d["started_at"]
        d_end = d["called_at"]
        while p_idx < len(all_parents) and all_parents[p_idx][0]["started_at"] <= d_start:
            p, is_override = all_parents[p_idx]
            heapq.heappush(active, (p["called_at"], p["id"], p["cc_session_id"], is_override))
            p_idx += 1
        while active and active[0][0] < d_start:
            heapq.heappop(active)
        containing = [item for item in active if item[0] >= d_end]
        if any(item[3] for item in containing):
            env_override_excluded += 1
            continue
        if not containing:
            no_mcp_parent += 1
        elif len(containing) == 1:
            sole_parent += 1
            p_cc = containing[0][2]
            if d["cc_session_id"] == p_cc:
                exact_agree += 1
            if root_sid(d["cc_session_id"]) == root_sid(p_cc):
                root_agree += 1
        else:
            multi_parent += 1
            if any(root_sid(d["cc_session_id"]) == root_sid(item[2]) for item in containing):
                multi_root_agree += 1

    return {
        "available": True,
        "door_rows_with_session": len(doors),
        "sole_mcp_parent": sole_parent,
        "agree_root_session": root_agree,
        "agree_exact": exact_agree,
        "agree_root_pct": round(100.0 * root_agree / sole_parent, 1) if sole_parent else None,
        "multi_mcp_parent": multi_parent,
        "multi_parent_any_root_agree": multi_root_agree,
        "no_mcp_parent": no_mcp_parent,
        "env_override_excluded": env_override_excluded,
    }


def class_table(rows) -> list[dict]:
    """Per unit: its calls and the ok / refusal / failure / other counts, most calls first.

    A refusal is an exit-2 error (the box contract: refused, nothing written). The probe counts it
    apart from a failure; whether a refusal is healthy teaching is for the reader to judge.
    """
    agg: dict = defaultdict(lambda: {"calls": 0, "ok": 0, "refusal": 0, "failure": 0, "other": 0})
    for r in rows:
        a = agg[r["unit"]]
        a["calls"] += 1
        a[r["cls"]] += 1
    return [{"unit": unit, **a}
            for unit, a in sorted(agg.items(), key=lambda kv: (-kv[1]["calls"], kv[0]))]


def print_door_header(r) -> None:
    """What the door view adds to the text report: the class table and its caveats."""
    print("=== door rows: calls per unit by class (refusal = exit 2, failure = any other exit) ===")
    print(f"{'unit':<44}{'calls':>6}{'ok':>6}{'refusal':>9}{'failure':>9}{'other':>7}")
    for t in r["class_table"]:
        print(f"{t['unit']:<44}{t['calls']:>6}{t['ok']:>6}{t['refusal']:>9}{t['failure']:>9}"
              f"{t['other']:>7}")
    print(f"  nested rows left out: {r['nested_excluded']} "
          "(a verb's helper call inside its own run; --include-nested keeps them)")
    print(f"  {r['no_conversation_calls']} of {r['calls']} calls have no cc_session_id (a hook or "
          "a test run): each one is a conversation of its own in the repeat and recovery tables.")
    if r.get("door_clients"):
        summary = ", ".join(
            f"{c['client']} {c['calls']} ({c['sessions']} conv)" for c in r["door_clients"]
        )
        print(f"  by client_name: {summary}")
    sk = r.get("session_key_verification")
    if sk and sk.get("available") and sk.get("sole_mcp_parent"):
        print(
            f"  cc_session_id vs enclosing MCP run_command: "
            f"{sk['agree_root_session']}/{sk['sole_mcp_parent']} ({sk['agree_root_pct']}%) root-session match "
            f"({sk['no_mcp_parent']} without MCP parent, {sk['multi_mcp_parent']} multi-parent, "
            f"{sk['env_override_excluded']} env-override excluded)"
        )
    print(f"  NOTE: {r['session_key_note']}\n")



def adoption(rows, exclude: set[str] | None = None, since: str | None = None) -> list[dict]:
    """Who uses each unit: calls, distinct conversations, the class counts, first and last use.

    `exclude` holds conversation keys (`cc_session_id`) to leave out, usually the session that built
    the unit; `since` is a UTC lower bound on `called_at` that includes its own timestamp. A unit
    that only an excluded conversation used does not appear. The rows are door rows
    (`load_rows(rows="door")`), so a nested helper call is not counted as a use.
    """
    exclude = exclude or set()
    agg: dict = {}
    for r in rows:
        if r["skey"] in exclude or (since is not None and r["called_at"] < since):
            continue
        a = agg.setdefault(r["unit"], {"unit": r["unit"], "calls": 0, "ok": 0, "refusal": 0,
                                       "failure": 0, "other": 0, "no_conversation": 0,
                                       "first": r["called_at"], "last": r["called_at"],
                                       "_seen": set()})
        a["calls"] += 1
        a[r["cls"]] += 1
        if r["no_conv"]:
            a["no_conversation"] += 1
        else:
            a["_seen"].add(r["skey"])
        a["first"] = min(a["first"], r["called_at"])
        a["last"] = max(a["last"], r["called_at"])
    out = []
    for a in sorted(agg.values(), key=lambda x: (-x["calls"], x["unit"])):
        seen = a.pop("_seen")
        out.append({"unit": a["unit"], "calls": a["calls"], "sessions": len(seen),
                    **{k: a[k] for k in ("ok", "refusal", "failure", "other", "no_conversation",
                                         "first", "last")}})
    return out


def print_adoption(table: list[dict]) -> None:
    print(f"{'unit':<44}{'calls':>6}{'conversations':>15}{'no conv':>9}{'ok':>6}{'refusal':>9}{'failure':>9}  first .. last")
    for t in table:
        print(f"{t['unit']:<44}{t['calls']:>6}{t['sessions']:>15}{t['no_conversation']:>9}{t['ok']:>6}"
              f"{t['refusal']:>9}{t['failure']:>9}  {t['first']} .. {t['last']}")
    if not table:
        print("  no door call left after --exclude-session and --since")



def print_mcp_sections(r) -> None:
    """The two sections that read MCP-only columns: run_command failures and calls by client."""
    cf = r["run_command_failures_recorded_as_success"]
    print("\n=== run_command failures recorded as success (FR-2; a floor) ===")
    if not cf["available"]:
        print(f"  not measured: {cf['reason']}")
    else:
        print(f"  success rows: {cf['success_rows']}   with output: {cf['with_output']}   "
              f"unreadable: {cf['unreadable']}   readable: {cf['readable']}")
        print(f"  failed: {cf['failed']} of {cf['readable']} readable "
              f"({cf['pct_of_readable']}%)   non-zero exit: {cf['nonzero_exit']}   "
              f"timed out: {cf['timed_out']}")
        print("  rows with no stored output are not judged: the real count is higher.")
        fc = cf.get("from_columns")
        if fc is not None:
            print(f"  from the result-fact columns (rows of a build that records them, with or "
                  f"without --debug): recorded {fc['recorded']} of {fc['success_rows']}   "
                  f"failed: {fc['failed']} ({fc['pct_of_recorded']}%)   "
                  f"non-zero exit: {fc['nonzero_exit']}   timed out: {fc['timed_out']}")
        causes = cf.get("no_exit_by_cause")
        if causes:
            print("  rows with no exit, by cause: " + ", ".join(
                f"{why} {n}" for why, n in sorted(causes.items(), key=lambda kv: -kv[1])))
            print("  a background start has no exit and nothing records the job's end: a build or a "
                  "test run that fails in the background is in none of these counts.")

    bc = r["by_client"]
    print("\n=== calls by MCP client (FR-3; `<null>` = no client recorded) ===")
    if not bc["available"]:
        print(f"  not measured: {bc['reason']}")
    else:
        for c in bc["clients"]:
            line = f"  {c['client']:<24}{c['calls']:>8} calls"
            if "with_output" in c:
                line += (f"   with output: {c['with_output']}   with facts: {c['with_facts']}"
                         f"   run_command recorded: {c['recorded']}   failed: {c['failed']}")
            print(line)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--db", type=Path, default=DEFAULT_DB)
    ap.add_argument("--days", type=int, default=None,
                    help="restrict to the last N days (default: whole retained corpus)")
    ap.add_argument("--session-key", choices=["sid", "cc"], default="sid",
                    help="sid = session_id (per-process, correct); cc = cc_session_id "
                         "(per-conversation, wrong on ~31%% of rows)")
    ap.add_argument("--calibrate", action="store_true",
                    help="compare immediate-repeat rates against TU-7's published figures")
    ap.add_argument("--null-detail", action="store_true",
                    help="list the unclassified population grouped by message prefix")
    ap.add_argument("--split-at", metavar="'YYYY-MM-DD HH:MM:SS'",
                    help="before/after comparison across this UTC cutoff, mix-adjusted")
    ap.add_argument("--clean-only", action="store_true",
                    help="with --split-at: drop calls served by a dirty (locally-modified) build")
    ap.add_argument("--rows", choices=["mcp", "door"], default="mcp",
                    help="mcp = the MCP server rows (default); door = the `call:<tool>` rows of "
                         "`codescout box`, `codescout py` and `codescout call`, per unit")
    ap.add_argument("--unit", metavar="PREFIX",
                    help="with --rows door: keep the units that start with PREFIX, "
                         "e.g. call:box/bugs/")
    ap.add_argument("--include-nested", action="store_true",
                    help="with --rows door: keep the rows a verb's helper wrote inside its own run")
    ap.add_argument("--client", action="append", default=[], metavar="NAME",
                    help="with --rows door: keep only door rows with this client_name; repeatable")
    ap.add_argument("--exclude-client", action="append", default=[], metavar="NAME",
                    help="with --rows door: drop door rows with this client_name; repeatable")
    ap.add_argument("--agents-only", action="store_true",
                    help="with --rows door: keep only interactive agent door rows "
                         "(cc_session_id set, no hook caller, no external non-door client_name)")
    ap.add_argument("--adoption", action="store_true",
                    help="with --rows door: per unit, calls, distinct conversations and classes "
                         "instead of the full report")
    ap.add_argument("--exclude-session", action="append", default=[], metavar="CC_ID",
                    help="with --adoption: leave out this conversation (cc_session_id); repeatable")
    ap.add_argument("--since", metavar="'YYYY-MM-DD HH:MM:SS'",
                    help="with --adoption: only calls at or after this UTC time")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()
    door = args.rows == "door"
    if args.adoption and not door:
        ap.error("--adoption needs --rows door")
    if not args.adoption and (args.since or args.exclude_session):
        ap.error("--since and --exclude-session need --adoption")
    if not door and (args.unit or args.include_nested or args.client or args.exclude_client or args.agents_only):
        ap.error("--unit, --include-nested, --client, --exclude-client and --agents-only need --rows door")

    clients = set(args.client) if args.client else None
    exclude_clients = set(args.exclude_client) if args.exclude_client else None

    if args.split_at:
        cmp = compare_split(args.db, args.split_at, args.clean_only, args.rows, args.unit,
                            args.include_nested, clients=clients,
                            exclude_clients=exclude_clients, agents_only=args.agents_only)
        if args.json:
            print(json.dumps(cmp, indent=2))
            return 0
        if "error" in cmp:
            print(f"ERROR: {cmp['error']}", file=sys.stderr)
            return 1
        bl = cmp["arm_blend"]
        print(f"cutoff {cmp['cutoff']}   clean_builds_only={cmp['clean_builds_only']}\n")
        dirty_col = "dropped" if cmp["clean_builds_only"] else "dirty"
        print(f"{'':8}{'calls':>8}{'errors':>8}{'rate':>9}{'builds':>8}{'procs':>7}"
              f"{dirty_col:>9}")
        for side in ("before", "after"):
            c = cmp[side]
            rate = c.get("rate", c.get("rate_crude"))
            dcount = (bl[side]["dirty_excluded"] if cmp["clean_builds_only"]
                      else bl[side]["dirty_in_arm"])
            print(f"{side:<8}{c['calls']:>8}{c['errors']:>8}{rate:>8}%"
                  f"{bl[side]['builds']:>8}{bl[side]['procs']:>7}{dcount:>9}")
        if cmp["clean_builds_only"]:
            print("  builds/procs describe the FILTERED arm; 'dropped' = dirty-build calls excluded")
        a = cmp["after"]
        print(f"\n  after, mix-adjusted to the BEFORE tool mix: {a['rate_mix_adjusted']}% "
              f"(coverage {a['mix_coverage']}%)")
        if "class_split" in cmp:
            print("  door rows: the rate above counts refusals and failures together; by class:")
            for side in ("before", "after"):
                cs = cmp["class_split"][side]
                print(f"    {side:<7} ok {cs['ok']}   refusal {cs['refusal']}   "
                      f"failure {cs['failure']}   other {cs['other']}")
        print(f"  effect: {cmp['effect_pp']}pp   Poisson noise: +/-{cmp['poisson_noise_pp']}pp"
              f"   => {cmp['sigma']} sigma")
        if cmp["calls_needed_per_arm_80pct"]:
            print(f"  POWER: ~{cmp['calls_needed_per_arm_80pct']:,} calls/arm for 80% @a=0.05; "
                  f"have {a['calls']:,} -> {cmp['shortfall_x']}x more needed")
        print(f"\n  NOTE: the after arm blends {bl['after']['builds']} builds across "
              f"{bl['after']['procs']} processes. It is not one condition.")
        print("  Do not quote the delta until the power line is satisfied.\n")
        print(f"{'tool':<17}{'n_bef':>7}{'r_bef':>8}{'n_aft':>7}{'r_aft':>8}   note")
        for t in cmp["per_tool"]:
            note = "underpowered" if t["underpowered"] else ""
            ra = "—" if t["rate_after"] is None else f"{t['rate_after']}%"
            print(f"{t['tool']:<17}{t['n_before']:>7}{t['rate_before']:>7}%"
                  f"{t['n_after']:>7}{ra:>8}   {note}")
        return 0

    if not args.db.exists():
        print(f"ERROR: no usage.db at {args.db}", file=sys.stderr)
        return 1

    nested_excluded = 0
    if door:
        every = load_rows(args.db, args.days, args.session_key, rows="door",
                          include_nested=True, unit=args.unit, clients=clients,
                          exclude_clients=exclude_clients, agents_only=args.agents_only)
        rows = every if args.include_nested else [r for r in every if not r["nested"]]
        nested_excluded = 0 if args.include_nested else len(every) - len(rows)
    else:
        rows = load_rows(args.db, args.days, args.session_key)
    errs = [r for r in rows if r["outcome"] in ERROR_OUTCOMES]
    if not rows:
        print("ERROR: empty corpus for that window", file=sys.stderr)
        return 1

    if args.adoption:
        exclude_set = set(args.exclude_session)
        scoped = [
            r for r in rows
            if r["skey"] not in exclude_set and (args.since is None or r["called_at"] >= args.since)
        ]
        table = adoption(scoped)
        if args.json:
            print(json.dumps({"rows": "door", "adoption": table,
                              "door_clients": door_clients(scoped),
                              "excluded_sessions": args.exclude_session, "since": args.since,
                              "nested_excluded": nested_excluded,
                              "session_key_note": DOOR_SESSION_NOTE}, indent=2))
        else:
            print_adoption(table)
            print(f"  nested rows left out: {nested_excluded}   NOTE: {DOOR_SESSION_NOTE}")
        return 0

    report = {
        "db": str(args.db),
        "session_key": ("cc_session_id" if door or args.session_key == "cc" else "session_id"),
        "window_days": args.days,
        "first_call": rows[0]["called_at"],
        "last_call": rows[-1]["called_at"],
        "calls": len(rows),
        "errors": len(errs),
        "error_pct": round(100.0 * len(errs) / len(rows), 2),
        "unclassified": sum(1 for r in errs if r["err_family"] is None),
        "coverage_by_tool": coverage_by_tool(rows),
        "immediate_repeat": immediate_repeat(rows, door_group if door else None),
        "calls_to_recovery": calls_to_recovery(rows, group=door_group if door else None),
        "error_runs": error_runs(rows),
    }
    if door:
        report["rows"] = "door"
        report["nested_excluded"] = nested_excluded
        report["class_table"] = class_table(rows)
        report["door_clients"] = door_clients(rows)
        report["session_key_verification"] = verify_door_session_key(
            args.db, args.days, clients=clients, exclude_clients=exclude_clients
        )
        report["no_conversation_calls"] = sum(1 for r in rows if r["no_conv"])
        report["session_key_note"] = DOOR_SESSION_NOTE
    else:
        report["run_command_failures_recorded_as_success"] = command_failures(args.db, args.days)
        report["by_client"] = by_client(args.db, args.days)
    if args.calibrate:
        report["calibration_vs_TU7"] = calibrate(report["immediate_repeat"])
    if args.null_detail:
        report["null_population"] = null_detail(rows)

    if args.json:
        print(json.dumps(report, indent=2))
        return 0

    r = report
    print(f"corpus: {r['calls']} calls, {r['errors']} errors ({r['error_pct']}%), "
          f"{r['unclassified']} unclassified")
    print(f"        {r['first_call']} .. {r['last_call']}  [key={r['session_key']}]")
    print(f"        NOTE: bounded by the 30-day retention sweep — a floor, not a total.\n")
    if door:
        print_door_header(r)

    print("=== err_family coverage by tool (errors >= 3) ===")
    print(f"{'tool':<18}{'errs':>6}{'null':>6}{'pct_null':>10}")
    for t in r["coverage_by_tool"]:
        if t["errors"] >= 3:
            print(f"{t['tool']:<18}{t['errors']:>6}{t['unclassified']:>6}{t['pct_null']:>9}%")

    print("\n=== immediate-repeat rate (TU-7's discriminator; families with n >= 5) ===")
    print(f"{'err_family':<34}{'n':>5}{'repeat':>8}{'rate':>8}{'proxy':>7}")
    for f in r["immediate_repeat"]:
        if f["errors"] >= 5:
            print(f"{f['err_family']:<34}{f['errors']:>5}{f['immediate_repeats']:>8}"
                  f"{f['repeat_rate']:>8}{f['via_msg_proxy']:>7}")
    print("  proxy = rows whose signature came from the message-prefix fallback, not a family")

    print("\n=== calls-to-recovery: cost of getting unstuck (families with n >= 5) ===")
    print("  a DIFFERENT question from immediate-repeat: that measures whether the message")
    print("  taught; this measures what recovery cost. They disagree, and both are real.")
    print(f"{'err_family':<34}{'n':>5}{'med':>5}{'p90':>5}{'mean':>7}{'unrec':>7}{'%unrec':>8}")
    for f in r["calls_to_recovery"]:
        if f["errors"] >= 5:
            med = "—" if f["median_calls"] is None else f["median_calls"]
            p90 = "—" if f["p90_calls"] is None else f["p90_calls"]
            mean = "—" if f["mean_calls"] is None else f["mean_calls"]
            print(f"{f['err_family']:<34}{f['errors']:>5}{med:>5}{p90:>5}{mean:>7}"
                  f"{f['unrecovered']:>7}{f['pct_unrecovered']:>7}%")
    print("  unrec = no success within 25 calls; EXCLUDED from med/p90/mean (censored, not 25).")

    er = r["error_runs"]
    print(f"\n=== consecutive-error runs (S-A candidate) ===")
    print(f"  runs total: {er['runs_total']}   len>=2: {er['runs_len_ge_2']}   "
          f"longest: {er['longest_run']}")
    print(f"  errors inside a run of >=2: {er['errors_inside_runs_ge_2']}/"
          f"{er['errors_total']} ({er['pct_errors_in_a_run']}%)")
    print(f"  length histogram: {er['run_length_histogram']}")

    if not door:
        print_mcp_sections(r)

    if args.calibrate:
        print("\n=== calibration vs TU-7 (2026-08-15, 13-project corpus) ===")
        print(f"{'err_family':<30}{'TU-7':>8}{'here':>8}{'n':>6}{'ratio':>8}")
        for c in r["calibration_vs_TU7"]:
            here = "—" if c["here"] is None else c["here"]
            ratio = "—" if c.get("ratio") is None else c["ratio"]
            n = c.get("n_here", "—")
            print(f"{c['err_family']:<30}{c['tu7']:>8}{here:>8}{n:>6}{ratio:>8}")
        print("  ordering agreement matters more than absolute agreement:")
        print("  different corpora (13 projects vs codescout-only).")

    if args.null_detail:
        print(f"\n=== unclassified population ({r['unclassified']} errors) ===")
        for n in r["null_population"]:
            print(f"{n['count']:>3}  {n['tool']:<16} {n['msg']}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
