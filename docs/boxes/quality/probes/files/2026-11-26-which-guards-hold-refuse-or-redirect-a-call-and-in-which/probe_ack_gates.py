#!/usr/bin/env python3
"""Count every guard that holds, refuses or redirects a call, and how the agent gets past it.

    codescout py <this file> [--db PATH ... | --all] [--since YYYY-MM-DD]
                                       [--show GATE] [--json] [--self-test]

One registry (`GATES`) says what each guard is: its CLASS, how a recorded row is recognised, and
what the override is. A new guard is one more row of the registry, not a new query. A refusal that
no row recognises lands in the `unregistered` list, so the registry cannot silently fall behind.

CLASSES (what the agent must do to get past the guard)
  ack         confirm with an `@ack_*` handle or `approve_write`: the call is held or refused first
  flag        resend with a flag (`force=true`)
  activate    change the workspace (`workspace=` on the call, or `workspace(action='activate')`)
  redirect    no override: use another tool or route
  validation  no override: the call was wrong; the file is restored

TWO SIGNALS, ONE ROW EACH
  held      the answer carries a top-level `pending_ack` (outcome `success`: nothing ran, nothing
            was written yet). `run_command` and a write outside the project root answer this way.
  refused   the row has an `err_family` (or any non-success outcome). Read-only and overwrite
            refusals also mint an `@ack_*` handle in the error text.

WAYS THIS MEASUREMENT RETURNS A PLAUSIBLE NUMBER INSTEAD OF AN ERROR
  - A held call has outcome `success`, so an error-rate query never sees it. Only the parsed
    `pending_ack` key does. A substring match on `output_json` also hits test output that prints
    the word, so the key is read from the top-level JSON of the answer only.
  - `command_held` in usage.db is 0 on old rows. It is not read here.
  - "Redeemed" joins a held handle to a later call that sends the same handle as `ack`, `command`
    or `path`, within one session. A write replayed by handle is recorded by a server older than
    the commit that adds the marker as the ORIGINAL stored input plus the pinned `workspace`
    (checked 2026-11-26: row 472989 against its refusal 472988), never as an `ack` key; a server
    with the marker keeps the `ack` the caller sent. So the redeemed figure of the write gates is
    0 for every row of an older binary and a real count only for a newer one: split by
    `codescout_sha` before reading it. A handle
    redeemed after the retention sweep, or by a server whose row was not recorded, also reads as
    not redeemed. The rate is a floor, and for the write gates it is not a measurement.
  - The `worktree` gate no longer exists in a binary built from the 2026-11-27 change that stops
    refusing writes when linked worktrees exist: its rows are history. Count it only on rows of
    older binaries.
  - An override sent up front (`acknowledge_risk=true`, `force=true`, `overwrite=true`) never
    makes a held row, so the guard never shows. Those are counted apart, as `sent up front`.
  - Retention sweeps old rows; every count is a floor of the window the database still holds.
  - `rm` target buckets read substrings of the command. They do not resolve a shell variable.
"""
import argparse
import collections
import dataclasses
import glob
import json
import os
import re
import sqlite3
import sys

HANDLE = re.compile(r"@ack_[0-9a-f]+")
HELD_TOP = re.compile(r'^\{\s*"pending_ack"\s*:\s*"(@ack_[0-9a-f]+)"')
MIN_CALLS = 20


@dataclasses.dataclass(frozen=True)
class Gate:
    id: str
    cls: str  # ack | flag | activate | redirect | validation
    override: str  # how the agent gets past it ("-" when it cannot)
    families: tuple = ()  # err_family values that mean this gate
    held: str = ""  # regex on the `reason` of a held answer


GATES = (
    Gate("cmd-rm", "ack", "@ack_* / acknowledge_risk", held=r"^rm with"),
    Gate("cmd-git", "ack", "@ack_* / acknowledge_risk", held=r"^git "),
    Gate(
        "cmd-other",
        "ack",
        "@ack_* / acknowledge_risk",
        held=r"^(dd |kill |mkfs|SQL DROP|chmod|matches custom pattern)",
    ),
    Gate("write-outside-root", "ack", "@ack_* / approve_write", held=r"outside the project root"),
    Gate("overwrite", "ack", "ack=@ack_* / overwrite=true", families=("target_already_exists",)),
    Gate("read-only", "ack", "ack=@ack_* / workspace=", families=("write_blocked_read_only",)),
    Gate("write-scope", "ack", "approve_write (not a hard denial)", families=("write_scope_denied",)),
    Gate("shrink", "flag", "force=true", families=("shrink_guard_blocked",)),
    Gate("worktree", "activate", "workspace= / activate", families=("worktree_activate_required",)),
    Gate("managed-doc", "redirect", "-", families=("librarian_managed_artifact",)),
    Gate("il3-pipe", "redirect", "-", families=("il3_pipe_to_trimmer",)),
    Gate("il3-shell-source", "redirect", "-", families=("il3_shell_on_source",)),
    Gate("il1-read-symbol", "flag", "force=true", families=("il1_read_overlaps_symbol",)),
    Gate("il2-structural-edit", "redirect", "-", families=("il2_structural_edit",)),
    Gate("edit-rename", "validation", "-", families=("replace_would_rename",)),
    Gate("edit-sibling", "validation", "-", families=("replace_dropped_sibling",)),
    Gate("edit-syntax", "validation", "-", families=("edit_would_break_syntax",)),
)
BY_FAMILY = {f: g for g in GATES for f in g.families}
HELD_RULES = [(re.compile(g.held), g) for g in GATES if g.held]
UP_FRONT = ("acknowledge_risk", "force", "overwrite")
RM_BUCKETS = (
    ("scratchpad", ("cc-tmp", "scratchpad")),
    ("tmp", ("/tmp/", "/var/tmp/", "/dev/shm/", "mktemp")),
    ("target", ("target",)),
    ("worktree", ("worktree",)),
    (".codescout", (".codescout",)),
)


def _json(text):
    try:
        return json.loads(text)
    except (TypeError, ValueError):
        return None


def held_of(output_json):
    """`(handle, reason)` when the answer is a top-level `pending_ack`, else None."""
    outer = _json(output_json)
    try:
        text = outer[0]["text"]
    except (KeyError, IndexError, TypeError):
        return None
    if not isinstance(text, str) or not text.startswith("{"):
        return None
    env = _json(text)
    if isinstance(env, dict):
        if "pending_ack" in env:
            return str(env["pending_ack"]), str(env.get("reason") or "")
        return None
    m = HELD_TOP.match(text)  # a truncated answer: the key leads, so the handle still reads
    return (m.group(1), "") if m else None


def classify(tool, outcome, family, error_msg, output_json):
    """`(gate_id | None, handle | None, kind)`. kind is held | refused | unregistered | ''."""
    if output_json and "pending_ack" in output_json:
        held = held_of(output_json)
        if held:
            handle, reason = held
            for rx, gate in HELD_RULES:
                if rx.search(reason):
                    return gate.id, handle, "held"
            return "held-unregistered", handle, "unregistered"
    gate = BY_FAMILY.get(family)
    if gate:
        m = HANDLE.search(error_msg or "")
        return gate.id, (m.group(0) if m else None), "refused"
    if outcome != "success":
        return f"{family or '(none)'}", None, "unregistered"
    return None, None, ""


def redeemed_handle(tool, input_json):
    """The `@ack_*` handle a call sends back, or None."""
    inp = _json(input_json)
    if not isinstance(inp, dict):
        return None
    for key in ("ack", "command", "path"):
        v = inp.get(key)
        if isinstance(v, str) and HANDLE.fullmatch(v.strip()):
            return v.strip()
    return None


def rm_bucket(command):
    for name, needles in RM_BUCKETS:
        if any(n in command for n in needles):
            return name
    return "other"


def analyze(con, since=None, until=None):
    gate_n = collections.Counter()  # (gate, tool) -> n
    sessions = collections.defaultdict(set)
    handles = {}  # (session, handle) -> gate, for ack gates
    redeemed = set()
    up_front = collections.Counter()  # (tool, param) -> n
    rm = collections.Counter()
    unreg = collections.Counter()
    no_input = 0
    where, args = "tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%'", []
    if since:
        where += " AND called_at >= ?"
        args.append(since)
    if until:
        where += " AND called_at < ?"
        args.append(until)
    total = con.execute(f"SELECT COUNT(*) FROM tool_calls WHERE {where}", args).fetchone()[0]
    have = {r[1] for r in con.execute("PRAGMA table_info(tool_calls)")}
    col = lambda c: c if c in have else "NULL"  # an old database lacks a column: read it as NULL
    conds = ["outcome != 'success'"]
    if "output_json" in have:
        conds.append("output_json LIKE '%pending_ack%'")
    if "input_json" in have:
        conds += ["input_json LIKE '%@ack_%'", "input_json LIKE '%acknowledge_risk%'",
                  "input_json LIKE '%\"force\"%'", "input_json LIKE '%\"overwrite\"%'"]
    narrow = " AND (" + " OR ".join(conds) + ")"
    select = ", ".join(col(c) for c in ("tool_name", "session_id", "outcome", "err_family",
                                        "error_msg", "output_json", "input_json"))
    for tool, sid, outcome, fam, msg, out, inp in con.execute(
        f"SELECT {select} FROM tool_calls WHERE {where}{narrow}",
        args,
    ):
        h = redeemed_handle(tool, inp)
        if h:
            redeemed.add((sid, h))
        parsed = _json(inp) if inp else None
        if isinstance(parsed, dict):
            for p in UP_FRONT:
                if parsed.get(p) in (True, "true", 1):
                    up_front[(tool, p)] += 1
        gate, handle, kind = classify(tool, outcome, fam, msg, out)
        if not kind:
            continue
        if kind == "unregistered":
            unreg[(tool, gate)] += 1
            continue
        gate_n[(gate, tool)] += 1
        sessions[gate].add(sid)
        if handle:
            handles[(sid, handle)] = gate
        if not inp:
            no_input += 1
        if gate == "cmd-rm" and isinstance(parsed, dict):
            rm[rm_bucket(str(parsed.get("command") or ""))] += 1
    per_gate = {}
    for g in GATES:
        tools = {t: n for (gid, t), n in gate_n.items() if gid == g.id}
        if "held-unregistered" == g.id or not tools:
            continue
        with_handle = [k for k, gid in handles.items() if gid == g.id]
        per_gate[g.id] = {
            "class": g.cls,
            "override": g.override,
            "n": sum(tools.values()),
            "sessions": len(sessions[g.id]),
            "per10k": round(10000 * sum(tools.values()) / total, 1) if total else 0.0,
            "tools": tools,
            "with_handle": len(with_handle),
            "redeemed": sum(1 for k in with_handle if k in redeemed),
        }
    return {
        "mcp_calls": total,
        "gates": per_gate,
        "held_unregistered": {t: n for (gid, t), n in gate_n.items() if gid == "held-unregistered"},
        "unregistered": {f"{t}:{f}": n for (t, f), n in unreg.items()},
        "up_front": {f"{t}:{p}": n for (t, p), n in up_front.items()},
        "rm_buckets": dict(rm),
        "rows_without_input": no_input,
    }


def discover():
    return sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))


def merge(results):
    out = {"mcp_calls": 0, "gates": {}, "unregistered": collections.Counter(),
           "up_front": collections.Counter(), "rm_buckets": collections.Counter(),
           "rows_without_input": 0, "held_unregistered": collections.Counter()}
    for r in results:
        out["mcp_calls"] += r["mcp_calls"]
        out["rows_without_input"] += r["rows_without_input"]
        for k in ("unregistered", "up_front", "rm_buckets", "held_unregistered"):
            out[k].update(r[k])
        for gid, g in r["gates"].items():
            m = out["gates"].setdefault(gid, {**g, "tools": collections.Counter(), "n": 0,
                                              "sessions": 0, "with_handle": 0, "redeemed": 0})
            m["tools"].update(g["tools"])
            for k in ("n", "sessions", "with_handle", "redeemed"):
                m[k] += g[k]
    for g in out["gates"].values():
        g["per10k"] = round(10000 * g["n"] / out["mcp_calls"], 1) if out["mcp_calls"] else 0.0
    return out


SILENT_MIN_BEFORE = 5  # a gate needs this many rows before the split to be called silent after it


def split_from(before, after):
    """Compare two `analyze`/`merge` results. A gate is SILENT when it had at least
    SILENT_MIN_BEFORE rows before, none after, and the after regime has at least MIN_CALLS calls:
    with less traffic, no row is not evidence that the gate stopped."""
    rows = {}
    for gid in sorted(set(before["gates"]) | set(after["gates"])):
        b, a = before["gates"].get(gid), after["gates"].get(gid)
        rows[gid] = {
            "class": (b or a)["class"],
            "before_n": b["n"] if b else 0,
            "before_per10k": b["per10k"] if b else 0.0,
            "after_n": a["n"] if a else 0,
            "after_per10k": a["per10k"] if a else 0.0,
        }
    silent = [
        gid
        for gid, r in rows.items()
        if r["before_n"] >= SILENT_MIN_BEFORE and r["after_n"] == 0 and after["mcp_calls"] >= MIN_CALLS
    ]
    return {
        "before_calls": before["mcp_calls"],
        "after_calls": after["mcp_calls"],
        "rows": rows,
        "silent": silent,
    }


def split_report(con, date):
    """One database, split at `date`: rows before it against rows from that day on."""
    return split_from(analyze(con, until=date), analyze(con, since=date))


def render_split(rep, date):
    lines = [f"split at {date}: before {rep['before_calls']} calls, from {date} on {rep['after_calls']} calls"]
    lines.append(f"{'class':10} {'gate':20} {'before':>7} {'/10k':>6} {'after':>7} {'/10k':>6}")
    order = {"ack": 0, "flag": 1, "activate": 2, "redirect": 3, "validation": 4}
    for gid, r in sorted(rep["rows"].items(), key=lambda kv: (order[kv[1]["class"]], -kv[1]["before_n"])):
        mark = "  SILENT" if gid in rep["silent"] else ""
        lines.append(
            f"{r['class']:10} {gid:20} {r['before_n']:7} {r['before_per10k']:6} {r['after_n']:7} {r['after_per10k']:6}{mark}"
        )
    if rep["silent"]:
        lines.append(
            f"SILENT = at least {SILENT_MIN_BEFORE} rows before, none after, and {MIN_CALLS}+ calls after: "
            "a change of regime (a default, a removed gate) is the first thing to check, not a defect of the agent."
        )
    return "\n".join(lines)


def render(res, skipped):
    lines = [f"mcp_calls={res['mcp_calls']}  (a count is a floor: retention sweeps old rows)"]
    lines.append(f"{'class':10} {'gate':20} {'n':>5} {'sess':>5} {'/10k':>6} {'redeemed':>9}  tools / override")
    order = {"ack": 0, "flag": 1, "activate": 2, "redirect": 3, "validation": 4}
    for gid, g in sorted(res["gates"].items(), key=lambda kv: (order[kv[1]["class"]], -kv[1]["n"])):
        red = f"{g['redeemed']}/{g['with_handle']}" if g["with_handle"] else "-"
        tools = ", ".join(f"{t} {n}" for t, n in sorted(g["tools"].items(), key=lambda kv: -kv[1]))
        lines.append(f"{g['class']:10} {gid:20} {g['n']:5} {g['sessions']:5} {g['per10k']:6} {red:>9}  {tools}  [{g['override']}]")
    if res["rows_without_input"]:
        lines.append(f"gate rows with no input_json: {res['rows_without_input']} (a server without --debug wrote none: up-front and redeemed counts are floors)")
    if res["rm_buckets"]:
        lines.append("cmd-rm targets (substring heuristic): " + ", ".join(f"{k} {v}" for k, v in res["rm_buckets"].most_common()))
    if res["up_front"]:
        lines.append("sent up front (guard never shows): " + ", ".join(f"{k} {v}" for k, v in res["up_front"].most_common(8)))
    if res["unregistered"]:
        lines.append("unregistered refusals (add to GATES or ignore): " + ", ".join(f"{k} {v}" for k, v in res["unregistered"].most_common(12)))
    if res["held_unregistered"]:
        lines.append(f"held with an unknown reason: {dict(res['held_unregistered'])}")
    if skipped:
        lines.append("skipped (fewer than %d calls): %s" % (MIN_CALLS, ", ".join(skipped)))
    return "\n".join(lines)


def show(con, gate_id, limit=15):
    """Print recent example rows of one gate, so a bucket can be read at the bytes."""
    for row in con.execute(
        "SELECT id, tool_name, outcome, err_family, error_msg, output_json, input_json FROM tool_calls"
        " WHERE tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' AND (outcome != 'success' OR output_json LIKE '%pending_ack%')"
        " ORDER BY id DESC"
    ):
        rid, tool, outcome, fam, msg, out, inp = row
        gate, _, kind = classify(tool, outcome, fam, msg, out)
        if gate != gate_id:
            continue
        print(rid, tool, (inp or "")[:200].replace("\n", " "))
        limit -= 1
        if not limit:
            break


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--db", action="append", default=[], help="a usage.db (repeatable); default .codescout/usage.db")
    ap.add_argument("--all", action="store_true", help="every ~/work/**/.codescout/usage.db")
    ap.add_argument("--since", help="only rows called at or after this date (YYYY-MM-DD)")
    ap.add_argument("--split-at", metavar="DATE", help="compare the rows before DATE with those from DATE on; names a gate that went silent")
    ap.add_argument("--show", metavar="GATE", help="print recent example rows of one gate")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args(argv)
    if a.self_test:
        return self_test()
    paths = discover() if a.all else (a.db or [".codescout/usage.db"])
    results, skipped, splits = [], [], []
    for p in paths:
        con = sqlite3.connect(f"file:{p}?mode=ro", uri=True)
        if a.show:
            show(con, a.show)
            continue
        if a.split_at:
            try:
                splits.append((analyze(con, until=a.split_at), analyze(con, since=a.split_at)))
            except sqlite3.Error as e:
                skipped.append(f"{p} ({e})")
            continue
        try:
            r = analyze(con, a.since)
        except sqlite3.Error as e:
            skipped.append(f"{p} ({e})")
            continue
        (results if r["mcp_calls"] >= MIN_CALLS else skipped).append(r if r["mcp_calls"] >= MIN_CALLS else p)
    if a.show:
        return 0
    if a.split_at:
        rep = split_from(merge([b for b, _ in splits]), merge([x for _, x in splits]))
        print(json.dumps(rep, indent=1) if a.json else render_split(rep, a.split_at))
        return 0
    res = merge(results)
    if a.json:
        print(json.dumps(res, indent=1, default=dict))
    else:
        print(render(res, skipped))
    return 0


def self_test():
    """One case per classification path, on a synthetic database."""
    con = sqlite3.connect(":memory:")
    con.execute(
        "CREATE TABLE tool_calls (id INTEGER PRIMARY KEY, tool_name TEXT, called_at TEXT DEFAULT '2026-11-26',"
        " outcome TEXT, session_id TEXT, err_family TEXT, error_msg TEXT, output_json TEXT, input_json TEXT)"
    )

    def out(env):
        return json.dumps([{"type": "text", "text": json.dumps(env)}])

    rows = [
        ("run_command", "success", "s1", None, None, out({"pending_ack": "@ack_00000001", "reason": "rm with --force or --recursive"}), json.dumps({"command": "rm -rf /tmp/x"})),
        ("run_command", "success", "s1", None, None, out({"exit_code": 0}), json.dumps({"command": "@ack_00000001"})),
        ("run_command", "success", "s2", None, None, out({"exit_code": 1, "stdout": '{"pending_ack":"@ack_1"}'}), "{}"),
        ("create_file", "success", "s1", None, None, out({"pending_ack": "@ack_00000002", "reason": "'/x' is outside the project root"}), json.dumps({"path": "/x"})),
        ("create_file", "recoverable_error", "s1", "target_already_exists", 'hint: call create_file(ack="@ack_0000000a")', None, "{}"),
        ("create_file", "success", "s1", None, None, None, json.dumps({"ack": "@ack_0000000a"})),
        ("edit_code", "recoverable_error", "s1", "shrink_guard_blocked", "shrink guard", None, "{}"),
        ("edit_code", "success", "s1", None, None, None, json.dumps({"force": True})),
        ("read_file", "recoverable_error", "s1", "librarian_managed_artifact", "x", None, "{}"),
        ("symbols", "recoverable_error", "s1", "brand_new_family", "x", None, "{}"),
    ]
    con.executemany(
        "INSERT INTO tool_calls (tool_name,outcome,session_id,err_family,error_msg,output_json,input_json) VALUES (?,?,?,?,?,?,?)",
        rows,
    )
    r = analyze(con)
    g = r["gates"]
    assert g["cmd-rm"]["n"] == 1 and g["cmd-rm"]["redeemed"] == 1, g.get("cmd-rm")  # a nested pending_ack is not a hold
    assert g["write-outside-root"]["n"] == 1 and g["write-outside-root"]["redeemed"] == 0
    assert g["overwrite"]["n"] == 1 and g["overwrite"]["redeemed"] == 1  # handle read from the error text
    assert g["shrink"]["class"] == "flag" and r["up_front"]["edit_code:force"] == 1
    assert g["managed-doc"]["class"] == "redirect"
    assert r["unregistered"] == {"symbols:brand_new_family": 1}, r["unregistered"]
    assert r["rm_buckets"] == {"tmp": 1}
    assert held_of(json.dumps([{"text": '{"pending_ack":"@ack_0000000f","reason":"tru'}])) == ("@ack_0000000f", "")
    print("self-test ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
