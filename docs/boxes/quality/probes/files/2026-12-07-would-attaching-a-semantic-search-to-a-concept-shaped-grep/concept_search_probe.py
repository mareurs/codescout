#!/usr/bin/env python3
"""Would attaching a semantic search to a concept-shaped grep have shown the agent a file it then opened?

Calibration probe for the concept-grep feature (spec
docs/superpowers/specs/2026-12-07-concept-grep-search-design.md, section 6). It replays the greps of
the last N days through the REAL detector and semantic search (`codescout concept-replay`, the
Rust command; this script never reimplements a detector rule) and labels each event from what the
agent opened next.

    codescout py <script> simulate [--days 30] [--k 5] [--sample 500] [--seed 7] [--max-events N]
    codescout py <script> live [--days 14] [--k 5]
    codescout py <script> --self-test

LIVE MODE reads the recorded `concept_searches` rows (outcome 'attached') joined to `tool_calls`
by tool_call_id: an attached row is FOLLOWED when one of the next K `tool_calls` rows of the same
cc_session_id names (input.path or input.file_path) a file of hits_json that grep_files_json does
not list. Limit: an attached row proves a block was sent, not that the agent read it (a server
that withholds search_by_description logs 'withheld', never 'attached'), so the rate is a
proxy, not proof the agent saw the block.

WHAT EACH PREDICATE LITERALLY COUNTS
  event      one grep the agent ran, from one of four sources:
               mcp_grep         a `tool_calls` row, tool_name='grep' (the MCP tool; hits parsed from the
                                rendered output_json text)
               run_command      a `tool_calls` row, tool_name='run_command' whose command contains a
                                grep/rg word; the Rust parser decides whether it is a grep event
               transcript_grep  a transcript `tool_use` named `Grep` (the native tool) that no
                                `tool_calls` row answers
               transcript_bash  a transcript `tool_use` named `Bash` whose command contains grep/rg
                                that no `tool_calls` row answers
             A `tool_calls` row is tied to its transcript position by `tool_use_id`, else by session +
             pattern (command) within 5 s. A native call with the same session + pattern within 5 s of
             a `tool_calls` row is the same event: the `tool_calls` one is kept.
  next K     the next K `tool_use` blocks of the same transcript file (a main thread or one subagent
             file), whatever their tool. Opened files: Read/Edit/Write.file_path and
             read_file/symbols/edit_code/edit_file.path, made relative to the project root (a
             `.worktrees/<name>/` prefix is stripped; a path outside the project is ignored).
  win        an opened file (that exists at HEAD) is among the replay's attached hit files and is not
             among the grep's own hit files NOR the single file the grep was scoped to (a grep on one file
             prints no file name, and a search scoped to that file can only return it: a SELF-WIN).
             `wins(all)` in the report counts self-wins, `wins(non-self)` excludes them: use non-self. An event whose opened files all no longer exist at HEAD
             is dropped; an event with no next call is dropped. An event with next calls that open
             nothing is a non-win.
  fired      at (threshold t, floor f): not vetoed, raw score >= t - 1e-6 (float32 scores), and >= 1 hit left after
             dropping hits whose score is below f (a hit without a score is kept).
  precision  wins among fired / fired.
  recall     wins among fired / (wins among fired + MISSED). MISSED = wins of searched events that
             scored below t (exact) + wins of the random sample of vetoed/low-score events times
             population / sample size (extrapolated). It is an ESTIMATE.

BLIND SPOTS (spec section 6, then ours)
  * The index is today's, not the one at grep time: a file added or moved since then is seen or missed.
  * This project's sessions use codescout heavily, unlike Harbor agents: the history is of agents who
    already search by description when they want to.
  * A replay does not show whether an agent reads the attachment.
  * Labels are a proxy: an agent opens a file for many reasons, and a hit the agent never needed that
    it happened to open counts as a win.
  * History is biased toward what the agent FOUND with grep: no search-by-description result was ever
    shown beside these greps.
  * The semantic search returns `score` only on a reranked or dense-only stack; on the default hybrid
    stack hits carry none, so the floor columns of the grid are then identical. The report says so.
  * The detector scores only 0.5..1.0 in steps of 0.1 (vetoed events have no score and are the whole
    "low" population); the report prints the histogram and a BASE RATE: the win rate of searched-anyway
    vetoed events on attached hits. A fired precision that does not clearly exceed it separates nothing.
  * A replayed search that times out has no hits: it counts as a non-win, which lowers precision and
    recall slightly (the report counts the timeouts).
"""

import argparse
import collections
import datetime as dt
import glob
import json
import math
import os
import random
import re
import sqlite3
import subprocess
import sys
import tempfile
import threading

SOURCES = ("mcp_grep", "run_command", "transcript_grep", "transcript_bash")
# The detector emits only 0.5, 0.6, 0.7, 0.8, 0.9, 1.0 for a non-vetoed event (src/concept_search/detect.rs:
# 0.5 phrase / 0.6 alternation, +0.2 ignore-case, +0.2 zero hits or +0.1 many hits), so 0.3/0.4 are not thresholds.
THRESHOLDS = [0.5, 0.6, 0.7, 0.8, 0.9]
EPS = 1e-6  # the replay emits float32 scores (0.699999988): compare with this slack
FLOORS = [0.0, 0.2, 0.3, 0.4, 0.5]
SEARCH_MIN = 0.5
DEDUP_SECS = 5.0
GREPCMD = re.compile(r"(^|[\s;&|(])(grep|egrep|fgrep|rg)(\s|$)")
OPEN_PATH_KEY = {
    "Read": "file_path",
    "Edit": "file_path",
    "Write": "file_path",
    "read_file": "path",
    "symbols": "path",
    "edit_code": "path",
    "edit_file": "path",
}
STOP = {
    "the", "and", "src", "for", "with", "grep", "self", "test", "tests", "path", "json", "toml",
    "docs", "head", "tail", "sort", "ignore", "case", "home", "marius", "work", "claude", "codescout",
}
GUARD_TEXT = ("blocked", "hook error", "No such tool", "denied", "not allowed")


# ----------------------------------------------------------------------------- paths


def project_root():
    env = os.environ.get("CODESCOUT_PROJECT")
    if env:
        return os.path.realpath(env)
    out = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
    ).stdout.strip()
    return os.path.realpath(out)


def norm_path(p, root):
    """Project-relative path, or None for a buffer handle, an empty string or a path outside."""
    if not isinstance(p, str) or not p or p.startswith("@"):
        return None
    if p.startswith("./"):
        p = p[2:]
    if os.path.isabs(p):
        r = root.rstrip("/") + "/"
        if not p.startswith(r):
            return None
        p = p[len(r):]
    m = re.match(r"^\.worktrees/[^/]+/(.*)$", p)
    if m:
        p = m.group(1)
    return p or None


def has_wildcard(p):
    return any(c in p for c in "*?[{")


# ----------------------------------------------------------------------------- hit parsing

_HDR = re.compile(r"^(\d+) match(?:es)?(?: \(capped\))?(?: in (\d+) (?:files?|blocks?))?")
_GROUP = re.compile(r"^ {0,2}(\S.*?) \((\d+)(?: of (\d+))?\)\s*$")
_FILEROW = re.compile(r"^ +(\d+)  (\S.*)$")


def unwrap_text(output_json):
    """The text of a `tool_calls.output_json` MCP envelope `[{"type":"text","text":...}]`."""
    if not output_json:
        return None
    try:
        v = json.loads(output_json)
    except ValueError:
        return None
    if isinstance(v, list) and v and isinstance(v[0], dict):
        t = v[0].get("text")
        return t if isinstance(t, str) else None
    return None


def parse_grep_text(text, files_mode, root):
    """Hits of a rendered MCP `grep` result: {"lines": n, "files": [..]} or None when unreadable.

    Shapes (verified on real rows): `N matches in M files` / `N matches` / `N matches (capped) in M
    files` / `N matches in M blocks` header, then `path (n)` group lines (also `path (n of m)`);
    a single-file result has the group line only; `mode=files` has `count  path` rows; `0 matches`.
    A result past the inline budget is `{"output_id", "summary"}`: the summary is parsed, the file
    list is then a floor."""
    if text is None:
        return None
    if text.lstrip().startswith("{"):
        try:
            obj = json.loads(text)
        except ValueError:
            return None
        text = obj.get("summary") if isinstance(obj, dict) else None
        if not isinstance(text, str):
            return None
    lines = text.split("\n")
    while lines and (lines[0].startswith("\u26a0") or not lines[0].strip()):
        lines = lines[1:]  # "⚠ Reads are resolving against ..." warning lines precede the header
    total = None
    m = _HDR.match(lines[0]) if lines else None
    if m:
        total = int(m.group(1))
    files, seen, grouped = [], set(), 0
    for ln in lines:
        if files_mode:
            fm = _FILEROW.match(ln)
            if not fm:
                continue
            f = norm_path(fm.group(2).strip(), root)
            grouped += int(fm.group(1))
        else:
            gm = _GROUP.match(ln)
            if not gm:
                continue
            f = norm_path(gm.group(1), root)
            grouped += int(gm.group(3) or gm.group(2))
        if f and f not in seen:
            seen.add(f)
            files.append(f)
    if total is None:
        if not files and not (lines and lines[0].startswith("0 match")):
            return None
        total = grouped
    return {"lines": total, "files": files}


def file_at_head(root, p):
    return os.path.isfile(os.path.join(root, p))


def parse_stdout_hits(stdout, exit_code, root, exists=None):
    """A grep command's hits: exit 1 is no match, else one hit per non-empty line (as the Rust live path
    counts them). The file is the text before the first `:`, accepted only when it is a file at HEAD:
    this drops line numbers (`12:text` of a single-file grep), `--` separators and the `file-12-text`
    context lines of -A/-B/-C, which are not `file:` rows. A single-file grep therefore records NO file."""
    if exit_code == 1:
        return {"lines": 0, "files": []}
    exists = exists or (lambda p: file_at_head(root, p))
    n, files, seen = 0, [], set()
    for ln in (stdout or "").split("\n"):
        if not ln:
            continue
        n += 1
        prefix = ln.split(":", 1)[0]
        if not prefix or prefix.isdigit() or prefix == "--":
            continue
        f = norm_path(prefix, root)
        if f and f not in seen and exists(f):
            seen.add(f)
            files.append(f)
    return {"lines": n, "files": files}


def parse_run_command_row(output_json, command_exit, root):
    text = unwrap_text(output_json)
    if text is None:
        return None
    try:
        obj = json.loads(text)
    except ValueError:
        return None
    if not isinstance(obj, dict) or not isinstance(obj.get("stdout"), str):
        return None
    code = command_exit if command_exit is not None else obj.get("exit_code")
    return parse_stdout_hits(obj["stdout"], code, root)


def parse_native_grep_result(text, root):
    """Hits of a native `Grep` tool_result (plain text): `No matches found`, `Found N files` + paths,
    or `path:line:text` / `path-line-text` rows."""
    if text is None:
        return None
    if text.startswith("No matches"):
        return {"lines": 0, "files": []}
    ls = text.split("\n")
    if ls and ls[0].startswith("Found "):
        files = [f for f in (norm_path(x.strip(), root) for x in ls[1:]) if f]
        return {"lines": len(files), "files": list(dict.fromkeys(files))}
    files, n = [], 0
    for ln in ls:
        m = re.match(r"^(\S.*?):(\d+):", ln)
        if m:
            n += 1
            f = norm_path(m.group(1), root)
            if f and f not in files:
                files.append(f)
    return {"lines": n, "files": files} if n else None


def parse_native_bash_result(text, is_error, root):
    if text is None:
        return None
    if is_error:
        return {"lines": 0, "files": []} if text.startswith("Exit code 1") else None
    return parse_stdout_hits(text, 0, root)


# ----------------------------------------------------------------------------- transcripts


def to_epoch(s):
    if not s:
        return None
    try:
        d = dt.datetime.fromisoformat(s.replace("Z", "+00:00"))
    except ValueError:
        return None
    if d.tzinfo is None:
        d = d.replace(tzinfo=dt.timezone.utc)
    return d.timestamp()


def words_of(s):
    return {w for w in re.split(r"[^a-z0-9]+", s.lower()) if len(w) >= 3 and w not in STOP}


def base_name(name):
    return name.split("__")[-1] if name.startswith("mcp__") else name


def text_of(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict))
    return ""


class Transcripts:
    """Every tool_use of the scanned transcript files, in order, per thread (file)."""

    def __init__(self, root):
        self.root = root
        self.threads = {}  # key -> list of rec dicts
        self.by_id = {}  # tool_use id -> (thread, idx)
        self.mcp_fallback = collections.defaultdict(list)  # (sid, base, key) -> [(ts, thread, idx)]
        self.natives = []  # native Grep / Bash grep tool_use
        self.native_set = set()
        self.natives_ok = True
        self.sids = set()  # session ids seen in the loaded transcripts
        self.results = {}  # id -> (is_error, text) for natives

    def feed_line(self, thread, line, want_results):
        """Take one transcript JSON line. `want_results`: ids whose tool_result is kept."""
        has_use = '"tool_use"' in line
        if not has_use and '"tool_result"' not in line:
            return
        try:
            d = json.loads(line)
        except ValueError:
            return
        m = d.get("message")
        if not isinstance(m, dict) or not isinstance(m.get("content"), list):
            return
        ts = to_epoch(d.get("timestamp"))
        sid = d.get("sessionId")
        if sid:
            self.sids.add(sid)
        for b in m["content"]:
            if not isinstance(b, dict):
                continue
            if b.get("type") == "tool_use" and isinstance(b.get("id"), str):
                self._tool_use(thread, b, ts, sid)
            elif b.get("type") == "tool_result":
                tid = b.get("tool_use_id")
                if tid in want_results and tid not in self.results:
                    self.results[tid] = (bool(b.get("is_error")), text_of(b.get("content")))

    def _tool_use(self, thread, b, ts, sid):
        tid, name = b["id"], b.get("name", "")
        lst = self.threads.setdefault(thread, [])
        if tid in self.by_id:
            t0, i0 = self.by_id[tid]
            rec = self.threads[t0][i0]
            if rec["ts"] is None and ts is not None:
                rec["ts"] = ts
            return
        inp = b.get("input") if isinstance(b.get("input"), dict) else {}
        base = base_name(name)
        opened = []
        k = OPEN_PATH_KEY.get(base)
        if k and isinstance(inp.get(k), str):
            p = norm_path(inp[k], self.root)
            if p:
                opened.append(p)
        gwords, gkey = None, None
        if base in ("grep", "Grep") and isinstance(inp.get("pattern"), str):
            gwords, gkey = words_of(inp["pattern"]), inp["pattern"]
        elif base in ("run_command", "Bash") and isinstance(inp.get("command"), str):
            if GREPCMD.search(inp["command"]):
                gwords = words_of(re.sub(r"^\s*cd\s+\S+\s*(&&|;)\s*", "", inp["command"]))
                gkey = inp["command"]
        rec = {"id": tid, "ts": ts, "opened": opened, "gwords": gwords, "sid": sid}
        lst.append(rec)
        idx = len(lst) - 1
        self.by_id[tid] = (thread, idx)
        if name.startswith("mcp__") and base in ("grep", "run_command") and gkey is not None:
            self.mcp_fallback[(sid, base, gkey)].append((ts, thread, idx))
        if name in ("Grep", "Bash") and gkey is not None and self.natives_ok:
            self.native_set.add(tid)
            self.natives.append(
                {"id": tid, "thread": thread, "idx": idx, "ts": ts, "sid": sid, "kind": name, "input": inp}
            )

    def scan(self, files, want_results_fn=None):
        # one pass is enough: a tool_result follows its tool_use, so the natives seen so far are wanted
        for f, natives_ok in files:
            self.natives_ok = natives_ok
            with open(f, errors="replace") as fh:
                for line in fh:
                    self.feed_line(f, line, self.native_set)
        return self

    def anchor_for(self, tool_use_id, sid, base, key, ts):
        if tool_use_id and tool_use_id in self.by_id:
            return self.by_id[tool_use_id]
        best = None
        for t, thread, idx in self.mcp_fallback.get((sid, base, key), ()):
            if t is not None and ts is not None and abs(t - ts) <= DEDUP_SECS:
                d = abs(t - ts)
                if best is None or d < best[0]:
                    best = (d, thread, idx)
        return (best[1], best[2]) if best else None


def db_session_ids(root, days):
    """Session ids (the part of `cc_session_id` before `/`) of the window's grep rows."""
    return {r[5].split("/")[0] for r in db_rows(root, days) if r[5]}


def transcript_files(days, sids=()):
    """[(file, natives_ok)]. Every transcript of this project's directories (and worktree directories)
    modified in the window, with natives_ok True; plus, from any other project directory, the files of
    the sessions that `tool_calls` names (a session started elsewhere that used this project's server),
    with natives_ok False: their position anchors a row, their own greps are another project's."""
    cutoff = dt.datetime.now().timestamp() - days * 86400
    out = {}
    base = os.path.expanduser("~")
    for prof in sorted(glob.glob(os.path.join(base, ".claude*"))):
        for d in glob.glob(os.path.join(prof, "projects", "*")):
            name = os.path.basename(d)
            mine = name == PROJECT_DIR or name.startswith(PROJECT_DIR + "--worktrees-")
            cands = glob.glob(os.path.join(d, "*.jsonl")) + glob.glob(os.path.join(d, "*", "subagents", "*.jsonl"))
            for f in cands:
                sid = os.path.basename(f)[:-6] if f.endswith(".jsonl") and os.sep + "subagents" + os.sep not in f \
                    else f.split(os.sep)[-3]
                if not mine and sid not in sids:
                    continue
                try:
                    if os.path.getmtime(f) < cutoff:
                        continue
                except OSError:
                    continue
                out[f] = out.get(f, False) or mine
    return sorted(out.items())


PROJECT_DIR = "-home-marius-work-claude-codescout"


# ----------------------------------------------------------------------------- events


class Drops(collections.Counter):
    pass


def db_rows(root, days):
    path = os.path.join(root, ".codescout", "usage.db")
    c = sqlite3.connect("file:%s?mode=ro" % path, uri=True)
    q = (
        "select id, tool_name, called_at, input_json, output_json, cc_session_id, tool_use_id, outcome,"
        " command_exit from tool_calls where tool_name in ('grep','run_command')"
        " and called_at >= datetime('now', ?) order by id"
    )
    for row in c.execute(q, ("-%d day" % days,)):
        yield row
    c.close()


def make_events(root, days, tr, drops):
    """Events of all four sources, deduplicated. `tr` is a scanned Transcripts."""
    events = []
    db_keys = collections.defaultdict(list)  # (sid, pattern-or-command) -> [ts]
    for rid, tool, called_at, inp_s, out_s, ccsid, tuid, outcome, cexit in db_rows(root, days):
        try:
            inp = json.loads(inp_s) if inp_s else None
        except ValueError:
            inp = None
        if not isinstance(inp, dict):
            drops["db_input_unreadable"] += 1
            continue
        sid = ccsid.split("/")[0] if ccsid else None
        if tool == "run_command":
            cmd = inp.get("command")
            if not isinstance(cmd, str) or not GREPCMD.search(cmd):
                continue  # not a candidate: not counted as a drop
            key, base, src = cmd, "run_command", "run_command"
        else:
            key, base, src = inp.get("pattern"), "grep", "mcp_grep"
            if not isinstance(key, str):
                drops["db_input_unreadable"] += 1
                continue
        ts = to_epoch(called_at.replace(" ", "T") + "+00:00")
        db_keys[(sid, key)].append(ts)
        if outcome != "success":
            drops["tool_error"] += 1
            continue
        anchor = tr.anchor_for(tuid, sid, base, key, ts)
        if anchor is None:
            # the three causes of a row with no transcript position (spread over a few sessions, not recent days)
            drops["no_tool_use_id" if not tuid else "id_in_no_loaded_transcript" if sid in tr.sids
                  else "session_without_transcript"] += 1
            continue
        if src == "mcp_grep":
            hits = parse_grep_text(unwrap_text(out_s), inp.get("mode") == "files", root)
            if isinstance(inp.get("path"), str):
                p = norm_path(inp["path"], root)
                inp = dict(inp, path=p if p is not None else inp["path"])
        else:
            hits = parse_run_command_row(out_s, cexit, root)
        events.append(
            {"source": src, "input": inp, "hits": hits, "thread": anchor[0], "idx": anchor[1], "ts": ts}
        )
    for n in tr.natives:
        is_err, text = tr.results.get(n["id"], (None, None))
        if is_err and any(g in (text or "") for g in GUARD_TEXT):
            drops["native_refused"] += 1
            continue
        key = n["input"].get("pattern") if n["kind"] == "Grep" else n["input"].get("command")
        if any(
            t is not None and n["ts"] is not None and abs(t - n["ts"]) <= DEDUP_SECS
            for t in db_keys.get((n["sid"], key), ())
        ):
            drops["native_dup_of_tool_calls"] += 1
            continue
        if n["kind"] == "Grep":
            inp = {"pattern": n["input"].get("pattern")}
            if isinstance(n["input"].get("path"), str):
                inp["path"] = norm_path(n["input"]["path"], root) or n["input"]["path"]
            if isinstance(n["input"].get("glob"), str):
                inp["glob"] = n["input"]["glob"]
            if n["input"].get("-i"):
                inp["ignore_case"] = True
            if is_err:
                drops["native_error"] += 1
                continue
            hits = parse_native_grep_result(text, root)
            src = "transcript_grep"
            rsrc = "mcp_grep"
        else:
            inp = {"command": n["input"]["command"]}
            if is_err and not (text or "").startswith("Exit code 1"):
                drops["native_error"] += 1
                continue
            hits = parse_native_bash_result(text, is_err, root)
            src = "transcript_bash"
            rsrc = "run_command"
        events.append(
            {"source": src, "replay_source": rsrc, "input": inp, "hits": hits,
             "thread": n["thread"], "idx": n["idx"], "ts": n["ts"]}
        )
    for e in events:
        e.setdefault("replay_source", "mcp_grep" if e["source"] in ("mcp_grep", "transcript_grep") else "run_command")
    events.sort(key=lambda e: (e["ts"] or 0.0))
    for i, e in enumerate(events):
        e["id"] = str(i)
    return events


def next_k(tr, e, k):
    lst = tr.threads[e["thread"]]
    return lst[e["idx"] + 1 : e["idx"] + 1 + k]


def label_inputs(tr, e, k, root, exists):
    """(status, opened_existing): status is 'ok', 'no_next_calls' or 'label_files_gone'."""
    calls = next_k(tr, e, k)
    if not calls:
        return "no_next_calls", set()
    opened = [p for c in calls for p in c["opened"]]
    fileish = [p for p in opened if not has_wildcard(p)]
    present = {p for p in fileish if exists(p)}
    gone = [p for p in fileish if not exists(p) and os.path.splitext(p)[1]]
    if gone and not present and not any(exists_dir(root, p) for p in fileish):
        return "label_files_gone", set()
    return "ok", present


def exists_dir(root, p):
    return os.path.isdir(os.path.join(root, p))


def is_win(opened, hit_paths, grep_files):
    return bool((opened & set(hit_paths)) - set(grep_files or ()))


def repeat_run(tr, e, window=10):
    """The event sits in a run of >= 2 greps of its thread within `window` calls sharing a word."""
    lst = tr.threads[e["thread"]]
    me = lst[e["idx"]]["gwords"]
    if not me:
        return False
    lo, hi = max(0, e["idx"] - window), min(len(lst), e["idx"] + window + 1)
    return any(j != e["idx"] and lst[j]["gwords"] and (lst[j]["gwords"] & me) for j in range(lo, hi))


# ----------------------------------------------------------------------------- replay


def replay_bin(root):
    env = os.environ.get("CODESCOUT_BIN")
    if env:
        return env
    rel = os.path.join(root, "target", "release", "codescout")
    return rel if os.path.exists(rel) else "codescout"


def run_replay(root, lines, min_score, label, binary=None, stderr_path=None):
    """One `concept-replay` process over `lines` (list of JSON strings); returns the parsed output
    lines in order (None where the process produced none)."""
    binary = binary or replay_bin(root)
    errf = open(stderr_path or os.devnull, "w")
    p = subprocess.Popen(
        [binary, "concept-replay", "--project", root, "--search-min-score", str(min_score)],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errf, text=True, errors="replace",
    )

    def feed():
        try:
            for ln in lines:
                p.stdin.write(ln + "\n")
            p.stdin.close()
        except (BrokenPipeError, OSError):
            pass

    th = threading.Thread(target=feed, daemon=True)
    th.start()
    out = []
    for ln in p.stdout:
        try:
            out.append(json.loads(ln))
        except ValueError:
            out.append({"error": "unreadable replay line"})
        if len(out) % 250 == 0:
            print("  %s: %d/%d" % (label, len(out), len(lines)), file=sys.stderr, flush=True)
    p.wait()
    th.join(timeout=5)
    errf.close()
    if p.returncode not in (0, None):
        print("  replay exited %s" % p.returncode, file=sys.stderr)
    out += [None] * (len(lines) - len(out))
    return out


def replay_line(e, force=False):
    return json.dumps(
        {"id": e["id"], "source": e["replay_source"], "input": e["input"], "hits": e["hits"],
         "force_search": force}
    )


# ----------------------------------------------------------------------------- grid


def est_bytes(hits):
    """Estimated size of the attached block: a ~150-byte header and, per hit, the path, the line span,
    a score and a symbol name (modelled as 24 bytes; the replay has no symbol)."""
    return 150 + sum(len(h["path"]) + 24 + 20 for h in hits)


def kept_hits(rec, floor):
    return [h for h in rec["hits"] if h.get("score") is None or h["score"] >= floor]


def normal_half(p, n):
    """Half width of a 95% normal-approximation (Wald) interval on a proportion."""
    return 1.96 * math.sqrt(p * (1 - p) / n) if n else 0.0


def grep_files_of(e, root, exists=None):
    """(files the grep itself showed, the file a single-file scope pins). A grep on ONE file prints
    `12:text` (no file name) or nothing, so its hit files are empty; the replay then searches with the
    path scope = that file, which can only return that file, and the agent's next call opens it: a self-win.
    The pinned file is therefore also treated as a file the grep showed."""
    exists = exists or (lambda p: file_at_head(root, p))
    gfiles = set((e["hits"] or {}).get("files") or [])
    sf = None
    sc = e.get("scope") or {}
    if sc.get("kind") in ("path", "file") and isinstance(sc.get("path"), str):
        p = norm_path(sc["path"], root) or sc["path"]
        if not has_wildcard(p) and exists(p):
            sf = p
    return gfiles, sf


def cell(recs, low_pop, low_sample, t, fl):
    """Metrics of one (threshold, floor) over `recs` (searched events) and the low/vetoed population
    `low_pop` of the same slice with its forced sample `low_sample` (lists of recs / events).
    `wins_all` counts self-wins; `wins` (the number to use) excludes them. Recall uses `wins`."""
    fired = [r for r in recs if not r["vetoed"] and r["score"] >= t - EPS and kept_hits(r, fl)]
    wins = sum(1 for r in fired if r["win"][fl])
    wins_all = sum(1 for r in fired if r["win_all"][fl])
    known_missed = sum(
        1 for r in recs if not r["vetoed"] and SEARCH_MIN - EPS <= r["score"] < t - EPS and r["win"][fl]
    )
    sample_wins = sum(1 for r in low_sample if r["win"][fl])
    extra = sample_wins * len(low_pop) / len(low_sample) if low_sample else None
    recall = None
    if extra is not None:
        denom = wins + known_missed + extra
        recall = wins / denom if denom else None
    nb = [est_bytes(kept_hits(r, fl)) for r in fired]
    return {
        "fired": len(fired), "wins": wins, "wins_all": wins_all,
        "precision": wins / len(fired) if fired else None,
        "precision_all": wins_all / len(fired) if fired else None,
        "recall": recall, "bytes": sum(nb) / len(nb) if nb else None,
        "sample_wins": sample_wins,
    }


def pct(x):
    return "  - " if x is None else "%3.0f%%" % (100 * x)


def pct_ci(p, n):
    return pct(p) if p is None else "%s +-%2.0f" % (pct(p), 100 * normal_half(p, n))


def combined_table(recs, low_pop, low_sample, population, floors):
    rows = ["  thr  floor  fired  rate   wins(all)  wins(non-self)  precision(non-self)  precision(all)  recall(est,non-self)  bytes(est)"]
    for t in THRESHOLDS:
        for fl in floors:
            c = cell(recs, low_pop, low_sample, t, fl)
            rows.append(
                "  %.1f  %.1f  %6d %5.1f%%  %8d  %13d   %-18s   %-13s   %-19s   %s"
                % (t, fl, c["fired"], 100 * c["fired"] / population if population else 0, c["wins_all"], c["wins"],
                   pct_ci(c["precision"], c["fired"]), pct(c["precision_all"]), pct(c["recall"]),
                   "-" if c["bytes"] is None else "%d" % c["bytes"])
            )
    return "\n".join(rows)


def matrix(recs, low_pop, low_sample, floors):
    rows = ["  thr  " + "".join(("floor %.1f" % f).ljust(30) for f in floors),
            "       " + "".join("fired/wins_all/wins prec rec".ljust(30) for _ in floors)]
    for t in THRESHOLDS:
        cells = []
        for fl in floors:
            c = cell(recs, low_pop, low_sample, t, fl)
            cells.append(("%d/%d/%d %s %s" % (c["fired"], c["wins_all"], c["wins"], pct(c["precision"]).strip(),
                                              pct(c["recall"]).strip())).ljust(30))
        rows.append("  %.1f  " % t + "".join(cells))
    return "\n".join(rows)


def base_rate(low_sample, fl):
    """The forced sample of vetoed events on ATTACHED hits: how often does an arbitrary event's
    attachment contain a file the agent opens next? Returns (attached, wins_all, wins_non_self)."""
    att = [r for r in low_sample if kept_hits(r, fl)]
    return len(att), sum(1 for r in att if r["win_all"][fl]), sum(1 for r in att if r["win"][fl])


# ----------------------------------------------------------------------------- simulate


def joined(events, outs, drops, cause):
    """(event, output) pairs; an output whose id is not the event's id is dropped with a cause."""
    for e, r in zip(events, outs):
        if r is None:
            drops[cause + "_missing"] += 1
        elif r.get("id") != e["id"]:
            drops[cause + "_id_mismatch"] += 1
        else:
            yield e, r


def simulate(args):
    root = project_root()
    drops = Drops()
    started = dt.datetime.now()
    files = transcript_files(args.days, db_session_ids(root, args.days))
    print("scanning %d transcript files" % len(files), file=sys.stderr, flush=True)
    tr = Transcripts(root).scan(files)
    events = make_events(root, args.days, tr, drops)
    cutoff = dt.datetime.now().timestamp() - args.days * 86400
    events = [e for e in events if e["ts"] is None or e["ts"] >= cutoff]
    total_candidates = len(events)
    rng = random.Random(args.seed)
    partial = False
    if args.max_events and len(events) > args.max_events:
        events = sorted(rng.sample(events, args.max_events), key=lambda e: e["ts"] or 0.0)
        partial = True
        for i, e in enumerate(events):
            e["id"] = str(i)
    print("%d events (of %d)" % (len(events), total_candidates), file=sys.stderr, flush=True)

    workdir = args.cache or tempfile.mkdtemp(prefix="concept-probe-")
    os.makedirs(workdir, exist_ok=True)
    errlog = os.path.join(workdir, "replay.stderr.log")

    # Pass 1: the detector over every event, no search (min score above any score): raw scores.
    pre = run_replay(root, [replay_line(e) for e in events], 9.0, "detector pass", stderr_path=errlog)
    versions = set()
    survivors = []
    for e, r in joined(events, pre, drops, "detector_pass"):
        if "detector_version" in r:
            versions.add(r["detector_version"])
        if r.get("error"):
            drops["replay_error"] += 1
            continue
        if not r.get("parsed"):
            drops["not_a_grep_event"] += 1
            continue
        e["score"], e["vetoed"], e["scope"] = r["score"], bool(r["vetoed"]), r.get("scope")
        status, opened = label_inputs(tr, e, args.k, root, lambda p: os.path.isfile(os.path.join(root, p)))
        if status != "ok":
            drops[status] += 1
            continue
        e["opened"] = opened
        e["gfiles"], e["self_file"] = grep_files_of(e, root)
        survivors.append(e)

    low = [e for e in survivors if e["vetoed"] or e["score"] < SEARCH_MIN - EPS]
    high = [e for e in survivors if not e["vetoed"] and e["score"] >= SEARCH_MIN - EPS]
    sample = rng.sample(low, min(args.sample, len(low)))
    sample_ids = {e["id"] for e in sample}
    search_set = high + sample
    print(
        "search set: %d scoring >= %.1f + %d forced sample (population of low/vetoed %d)"
        % (len(high), SEARCH_MIN, len(sample), len(low)), file=sys.stderr, flush=True,
    )
    t0 = dt.datetime.now()
    res = run_replay(
        root,
        [replay_line(e, force=e["id"] in sample_ids) for e in search_set],
        SEARCH_MIN - 1e-3, "search", stderr_path=errlog,
    )
    search_secs = (dt.datetime.now() - t0).total_seconds()

    recs, outcomes, scored_hits, all_hits = [], collections.Counter(), 0, 0
    for e, r in joined(search_set, res, drops, "search"):
        if r.get("error"):
            drops["search_error"] += 1
            continue
        outcomes[r.get("outcome")] += 1
        hits = []
        for h in r.get("hits") or []:
            p = norm_path(h.get("path"), root)
            if p and p not in e["gfiles"]:
                hits.append({"path": p, "score": h.get("score")})
        all_hits += len(hits)
        scored_hits += sum(1 for h in hits if h["score"] is not None)
        rec = {
            "e": e, "score": r["score"], "vetoed": bool(r["vetoed"]), "hits": hits,
            "sample": e["id"] in sample_ids, "outcome": r.get("outcome"),
        }
        selff = e["gfiles"] | ({e["self_file"]} if e["self_file"] else set())
        rec["win_all"] = {
            fl: is_win(e["opened"], [h["path"] for h in kept_hits(rec, fl)], e["gfiles"]) for fl in FLOORS}
        rec["win"] = {
            fl: is_win(e["opened"], [h["path"] for h in kept_hits(rec, fl)], selff) for fl in FLOORS}
        recs.append(rec)

    return report(args, root, partial, total_candidates, events, survivors, drops, versions, low, sample,
                  recs, outcomes, all_hits, scored_hits, tr, started, search_secs, len(search_set), high)


def slice_of(recs, low, sample, src):
    if src is None:
        return recs, low, [r for r in recs if r["sample"]]
    rr = [r for r in recs if r["e"]["source"] == src]
    ll = [e for e in low if e["source"] == src]
    ss = [r for r in rr if r["sample"]]
    return rr, ll, ss


def report(args, root, partial, total_candidates, events, survivors, drops, versions, low, sample, recs,
           outcomes, all_hits, scored_hits, tr, started, search_secs, search_n, high):
    L = []
    floors = FLOORS if scored_hits else [0.0]
    hdr = "PARTIAL RUN: --max-events %d of %d events, a seeded random subset; not the full history" % (
        args.max_events, total_candidates) if partial else "full run: every event of the window"
    L.append("concept-search calibration simulation  [%s]" % hdr)
    L.append(
        "date %s  days %d  K %d  sample %d  seed %d  DETECTOR_VERSION %s  replay bin %s"
        % (dt.date.today(), args.days, args.k, args.sample, args.seed,
           ",".join(str(v) for v in sorted(versions)) or "?", replay_bin(root))
    )
    L.append("started %s, search batch %d lines in %.0f s" % (started.strftime("%H:%M:%S"), search_n, search_secs))
    L.append("")
    L.append("READ THIS FIRST")
    L.append("  * wins(all) counts SELF-WINS: a grep scoped to ONE file prints no file name, so the replay's search")
    L.append("    (scoped to that file) can only return that file, which the agent then opens. wins(non-self) excludes")
    L.append("    them: the grep's scope file is treated as a file the grep showed. Use the non-self numbers.")
    L.append("  * ESTIMATES: recall and the base rates extrapolate / sample; bytes are modelled (no symbol names).")
    L.append("    fired/wins are COUNTS over the replayed history, and a win is still a proxy. '+-' is a 95%")
    L.append("    normal (Wald) interval on a proportion: treat small cells as noise.")
    L.append("")
    L.append("FUNNEL")
    by_src = collections.Counter(e["source"] for e in events)
    L.append("  events built (after dedup): %d   by source: %s" % (
        len(events), ", ".join("%s %d" % (s, by_src[s]) for s in SOURCES)))
    L.append("  labelled (survive drops):   %d   searched: %d  (score >= %.1f: %d, forced sample: %d of %d vetoed)" % (
        len(survivors), search_n, SEARCH_MIN, search_n - len(sample), len(sample), len(low)))
    L.append("  dropped by cause: " + (", ".join("%s %d" % kv for kv in sorted(drops.items())) or "none"))
    L.append("    (no_tool_use_id / id_in_no_loaded_transcript / session_without_transcript are rows with no transcript")
    L.append("     position; they cluster in a few sessions, not in recent days: no recency bias.)")
    L.append("  search outcomes: " + ", ".join("%s %d" % kv for kv in sorted(outcomes.items(), key=lambda kv: str(kv[0]))))
    L.append("  grep hits unknown (no result text parsed): %d of %d events" % (
        sum(1 for e in events if e["hits"] is None), len(events)))
    nfs = sum(1 for e in survivors if e["self_file"])
    L.append("  FILE-SCOPED events (scope = one file at HEAD): %d of %d labelled; %d of %d searched >= %.1f" % (
        nfs, len(survivors), sum(1 for e in high if e["self_file"]), len(high), SEARCH_MIN))
    L.append("  attached hits with a score: %d of %d%s" % (
        scored_hits, all_hits,
        "   -> NO hit carries a score: the five floor columns are identical and collapsed into one "
        "(CODESCOUT_RERANK=1 gives scores; ~40x slower)" if all_hits and not scored_hits else ""))
    L.append("")
    hist = collections.Counter(round(e["score"], 2) for e in survivors if not e["vetoed"])
    L.append("SCORE HISTOGRAM of labelled events (the detector emits only these values; vetoed events are the whole")
    L.append("'low' population: %d of %d labelled)" % (sum(1 for e in survivors if e["vetoed"]), len(survivors)))
    L.append("  " + "  ".join("%.1f: %d" % kv for kv in sorted(hist.items())))
    L.append("")
    L.append("COMBINED (all sources; threshold applies to the raw detector score)")
    rr, ll, ss = slice_of(recs, low, sample, None)
    L.append("  searched %d; vetoed population %d, forced sample %d, sample wins (all / non-self) at floor 0.0: %d / %d" % (
        len(rr), len(ll), len(ss), sum(1 for r in ss if r["win_all"][0.0]), sum(1 for r in ss if r["win"][0.0])))
    L.append(combined_table(rr, ll, ss, len(survivors), floors))
    L.append("")
    L.append("BASE RATE (forced sample of vetoed events, on ATTACHED hits: what chance alone gives)")
    fl0 = 0.0
    att, bw_all, bw = base_rate(ss, fl0)
    bp = bw / att if att else None
    L.append("  attached %d; wins raw %d (%s), wins non-self %d (%s)" % (
        att, bw_all, pct_ci(bw_all / att if att else None, att), bw, pct_ci(bp, att)))
    sep = []
    for t in THRESHOLDS:
        c = cell(rr, ll, ss, t, fl0)
        if c["precision"] is not None and bp is not None and \
                c["precision"] - normal_half(c["precision"], c["fired"]) > bp + normal_half(bp, att):
            sep.append(t)
        L.append("  threshold %.1f: fired precision (non-self) %s vs base rate %s" % (
            t, pct_ci(c["precision"], c["fired"]), pct_ci(bp, att)))
    L.append("  VERDICT: " + (
        "thresholds %s have a fired precision whose interval lies above the base rate's" % sep if sep else
        "NO threshold separates wins from non-wins: the interval of every fired precision overlaps the base rate."))
    L.append("")
    L.append("BY SOURCE   cell = fired/wins_all/wins(non-self) precision(non-self) recall(est)")
    for s in SOURCES:
        rr, ll, ss = slice_of(recs, low, sample, s)
        L.append("")
        L.append("  %s: labelled %d, searched %d, vetoed population %d, sample %d, sample wins (all/non-self) %d/%d" % (
            s, sum(1 for e in survivors if e["source"] == s), len(rr), len(ll), len(ss),
            sum(1 for r in ss if r["win_all"][0.0]), sum(1 for r in ss if r["win"][0.0])))
        if rr:
            L.append(matrix(rr, ll, ss, floors))
    L.append("")
    # repeat signal: in a run of >= 2 greps of one thread within 10 calls sharing a word
    lab_rep = [repeat_run(tr, e) for e in survivors]
    nv = [(e, x) for e, x in zip(survivors, lab_rep) if not e["vetoed"]]
    fired_w = [r for r in recs if not r["vetoed"] and r["score"] >= SEARCH_MIN - EPS and r["win"][0.0]]
    samp_w = [r for r in recs if r["sample"] and r["win"][0.0]]
    L.append("REPEAT SIGNAL (v2 question: share of events in a run of >=2 greps of one session within 10 calls sharing a word)")
    L.append("  BASE RATE: %d of %d labelled events (%s), %d of %d non-vetoed ones (%s)" % (
        sum(lab_rep), len(survivors), pct(sum(lab_rep) / len(survivors) if survivors else None),
        sum(1 for _, x in nv if x), len(nv), pct(sum(1 for _, x in nv if x) / len(nv) if nv else None)))
    L.append("  non-self wins among events scoring >= %.1f (floor 0.0): %d, in a repeat run: %d" % (
        SEARCH_MIN, len(fired_w), sum(1 for r in fired_w if repeat_run(tr, r["e"]))))
    L.append("  non-self wins among the vetoed sample: %d, in a repeat run: %d" % (
        len(samp_w), sum(1 for r in samp_w if repeat_run(tr, r["e"]))))
    L.append("  (a win in a repeat run means little unless it exceeds the base rate above)")
    L.append("")
    L.append("BLIND SPOTS")
    L.append("  1. The index is today's, not the one at grep time.")
    L.append("  2. This project's sessions use codescout heavily, unlike Harbor agents.")
    L.append("  3. A replay does not show whether an agent reads the attachment.")
    L.append("  Also: labels are a proxy (an agent opens a file for many reasons); history is biased toward what the")
    L.append("  agent found by grep (no search-by-description was shown beside it); timeouts count as non-wins;")
    L.append("  hits without a score are kept at every floor; a native Grep/Bash result is parsed from plain text.")
    text = "\n".join(L)
    print(text)
    return text


# ----------------------------------------------------------------------------- self-test


def _tu(tid, name, inp, ts, sid="S1"):
    return json.dumps({"sessionId": sid, "timestamp": ts, "message": {"content": [
        {"type": "tool_use", "id": tid, "name": name, "input": inp}]}})


def self_test():
    root = "/proj"
    drops = Drops()
    # transcript: a native Grep and the MCP grep that answers it (same pattern, 2 s apart), then K calls
    lines = [
        _tu("n1", "Grep", {"pattern": "route forward", "path": "/proj/src"}, "2026-12-01T10:00:00.000Z"),
        _tu("m1", "mcp__codescout__grep", {"pattern": "route forward"}, "2026-12-01T10:00:02.000Z"),
        _tu("r1", "Read", {"file_path": "/proj/src/forward.rs"}, "2026-12-01T10:00:05.000Z"),
        _tu("r2", "mcp__codescout__symbols", {"path": "src/seen.rs"}, "2026-12-01T10:00:06.000Z"),
        # second event: its next call opens only a file the grep itself showed
        _tu("m2", "mcp__codescout__grep", {"pattern": "other thing"}, "2026-12-01T10:05:00.000Z"),
        _tu("r3", "Read", {"file_path": "/proj/.worktrees/w1/src/seen.rs"}, "2026-12-01T10:05:03.000Z"),
    ]
    tr = Transcripts(root)
    for ln in lines:
        tr.feed_line("T", ln, {"n1"})
    assert len(tr.natives) == 1 and len(tr.by_id) == 6, (len(tr.natives), len(tr.by_id))
    # a duplicate line without a timestamp does not add a record and keeps the first position
    tr.feed_line("T", _tu("m1", "mcp__codescout__grep", {"pattern": "route forward"}, None), set())
    assert len(tr.threads["T"]) == 6
    # tool_calls rows -> events through the real dedup, with an in-memory db
    db = sqlite3.connect(":memory:")
    db.execute(
        "create table tool_calls (id integer, tool_name text, called_at text, input_json text,"
        " output_json text, cc_session_id text, tool_use_id text, outcome text, command_exit integer)"
    )
    env = lambda t: json.dumps([{"type": "text", "text": t}])
    db.execute("insert into tool_calls values (1,'grep','2026-12-01 10:00:02.500',?,?,?,?,?,NULL)", (
        json.dumps({"pattern": "route forward"}), env("0 matches"), "S1/agentX", "m1", "success"))
    db.execute("insert into tool_calls values (2,'grep','2026-12-01 10:05:00.300',?,?,?,?,?,NULL)", (
        json.dumps({"pattern": "other thing"}), env("2 matches\n\nsrc/seen.rs (2)\n     1: x"), "S1", None, "success"))
    global db_rows
    saved = db_rows
    db_rows = lambda r, d: iter(db.execute("select * from tool_calls").fetchall())
    try:
        events = make_events(root, 30, tr, drops)
    finally:
        db_rows = saved
    assert len(events) == 2, "dedup: %r %r" % (events, dict(drops))
    assert drops["native_dup_of_tool_calls"] == 1, dict(drops)
    assert [e["source"] for e in events] == ["mcp_grep", "mcp_grep"]
    e1, e2 = events
    assert e1["hits"] == {"lines": 0, "files": []}, e1["hits"]
    assert e2["hits"] == {"lines": 2, "files": ["src/seen.rs"]}, e2["hits"]  # row 2 has no tool_use_id: anchored by session+pattern+time
    exists = lambda p: p in ("src/forward.rs", "src/seen.rs")
    st1, o1 = label_inputs(tr, e1, 5, root, exists)
    st2, o2 = label_inputs(tr, e2, 5, root, exists)
    assert st1 == "ok" and o1 == {"src/forward.rs", "src/seen.rs"}, (st1, o1)
    assert st2 == "ok" and o2 == {"src/seen.rs"}, (st2, o2)  # .worktrees prefix stripped
    # win: replay shows forward.rs (opened, not in the grep's files); non-win: seen.rs is a grep hit file
    assert is_win(o1, ["src/forward.rs", "src/other.rs"], e1["hits"]["files"]) is True
    assert is_win(o2, ["src/seen.rs"], e2["hits"]["files"]) is False
    # a label whose files are gone is dropped; no next call is dropped
    assert label_inputs(tr, e1, 5, root, lambda p: False)[0] == "label_files_gone"
    assert label_inputs(tr, {"thread": "T", "idx": 5}, 5, root, exists)[0] == "no_next_calls"
    # hit parsing of the verified shapes
    h = parse_grep_text("35 matches in 15 files\n  … showing 30 of 35\n\nCargo.toml (3)\n    20: x\n\n  src/a.rs (4 of 9)\n    1: y", False, root)
    assert h == {"lines": 35, "files": ["Cargo.toml", "src/a.rs"]}, h
    assert parse_grep_text("src/x.rs (2)\n     4: a\n     5: b", False, root) == {"lines": 2, "files": ["src/x.rs"]}
    assert parse_grep_text("2 matches in 1 files\n      2  src/agent/mod.rs\n", True, root) == {"lines": 2, "files": ["src/agent/mod.rs"]}
    assert parse_grep_text("0 matches", False, root) == {"lines": 0, "files": []}
    ex2 = lambda p: p in ("a.rs", "b.rs", "src/x.rs")
    assert parse_stdout_hits("a.rs:1:x\n12:y\n./b.rs:3:z\n", 0, root, ex2)["files"] == ["a.rs", "b.rs"]
    # -A context rows (`file-13-text`, `--`) and a single-file `12:text` row record no (junk) file
    assert parse_stdout_hits("12:hit\n13-ctx\n--\n40:hit2\nsrc/x.rs-13-more: text\n", 0, root, ex2)["files"] == []
    # a warning line before the header is skipped
    assert parse_grep_text("\u26a0 Reads are resolving against x\n\n2 matches\n\nsrc/x.rs (2)\n 1: a", False, root) == {"lines": 2, "files": ["src/x.rs"]}
    assert parse_stdout_hits("", 1, root) == {"lines": 0, "files": []}
    # grid arithmetic: floor drops a low-score hit, an unscored hit survives
    rec = {"vetoed": False, "score": 0.5, "hits": [{"path": "a", "score": 0.2}, {"path": "b", "score": None}],
           "win": {f: True for f in FLOORS}, "win_all": {f: True for f in FLOORS}, "sample": False}
    assert len(kept_hits(rec, 0.3)) == 1 and len(kept_hits(rec, 0.0)) == 2
    c = cell([rec], [], [], 0.5, 0.3)
    assert c["fired"] == 1 and c["wins"] == 1 and c["recall"] is None
    assert cell([rec], [], [], 0.6, 0.0)["fired"] == 0
    # SELF-WIN: a single-file grep (`12:text`, so no hit file) scoped to src/seen.rs, then the agent opens
    # src/seen.rs: the replay's search (scoped to that file) returns it, but it is NOT a win.
    ev = {"hits": parse_stdout_hits("12:text\n", 0, root, exists), "scope": {"kind": "path", "path": "src/seen.rs"}}
    assert ev["hits"] == {"lines": 1, "files": []}, ev["hits"]
    gf, sf = grep_files_of(ev, root, exists)
    assert sf == "src/seen.rs", sf
    assert is_win({"src/seen.rs"}, ["src/seen.rs"], gf) is True  # win_all counts it ...
    assert is_win({"src/seen.rs"}, ["src/seen.rs"], gf | {sf}) is False  # ... the non-self win does not
    # a directory scope pins no file; a scope file that is gone at HEAD pins none
    assert grep_files_of({"hits": None, "scope": {"kind": "path", "path": "src"}}, root, exists)[1] is None
    assert grep_files_of({"hits": None, "scope": {"kind": "path", "path": "src/gone.rs"}}, root, exists)[1] is None
    # the v2 replay reports an existing single file as kind "file": the same rule as kind "path"
    assert grep_files_of({"hits": None, "scope": {"kind": "file", "path": "src/seen.rs"}}, root, exists)[1] == "src/seen.rs"
    # float32 scores compare with slack: 0.699999988 fires at 0.7
    rec = {"vetoed": False, "score": 0.699999988, "hits": [{"path": "a", "score": None}],
           "win": {f: True for f in FLOORS}, "win_all": {f: True for f in FLOORS}, "sample": False}
    assert cell([rec], [], [], 0.7, 0.0)["fired"] == 1
    live_self_test()
    print("self-test ok")

# ----------------------------------------------------------------------------- live mode


def _json_list(s):
    try:
        v = json.loads(s) if s else []
    except (TypeError, ValueError):
        return []
    return v if isinstance(v, list) else []


def _opened(input_json, root):
    """The project-relative file one `tool_calls` row names in input.path or input.file_path."""
    try:
        inp = json.loads(input_json) if input_json else {}
    except (TypeError, ValueError):
        return None
    if not isinstance(inp, dict):
        return None
    for key in ("path", "file_path"):
        n = norm_path(inp.get(key), root)
        if n:
            return n
    return None


def live_stats(conn, root, days, k):
    """Outcome counts and followed/not-followed numbers of the recorded `concept_searches` rows."""
    outcomes = collections.Counter()
    attached = []
    for tcid, source, outcome, hits_json, grep_json, nbytes, sid in conn.execute(
        "select c.tool_call_id, c.source, c.outcome, c.hits_json, c.grep_files_json, c.attached_bytes,"
        " t.cc_session_id from concept_searches c left join tool_calls t on t.id = c.tool_call_id"
        " where c.called_at >= datetime('now', ?) order by c.id",
        ("-%d day" % days,),
    ).fetchall():
        outcomes[outcome] += 1
        if outcome != "attached":
            continue
        hit_files = {norm_path(h.get("path"), root) for h in _json_list(hits_json) if isinstance(h, dict)}
        hit_files.discard(None)
        grep_files = {norm_path(p, root) for p in _json_list(grep_json)}
        new_files = hit_files - grep_files
        followed = False
        if sid:
            nxt = conn.execute(
                "select input_json from tool_calls where cc_session_id = ? and id > ? order by id limit ?",
                (sid, tcid, k),
            ).fetchall()
            followed = any(_opened(r[0], root) in new_files for r in nxt if _opened(r[0], root))
        attached.append({"source": source, "followed": followed, "bytes": nbytes or 0, "no_session": not sid})
    return outcomes, attached


def live_report(conn, root, days, k):
    outcomes, att = live_stats(conn, root, days, k)
    out = ["LIVE concept-search outcomes, last %d days, K=%d" % (days, k)]
    out.append("outcomes: " + (", ".join("%s=%d" % kv for kv in sorted(outcomes.items())) or "none"))
    if not att:
        out.append("0 attached: no concept_searches row with outcome 'attached' in the window "
                   "(the feature is opt-in: [concept_search] enabled)")
    else:
        def line(label, rows):
            f = sum(r["followed"] for r in rows)
            return "%s: %d attached, %d followed (%s), mean attached_bytes %.0f" % (
                label, len(rows), f, pct(f / len(rows)), sum(r["bytes"] for r in rows) / len(rows))
        out.append(line("all", att))
        for s in sorted({r["source"] for r in att}):
            out.append(line("  source " + s, [r for r in att if r["source"] == s]))
        ns = sum(r["no_session"] for r in att)
        if ns:
            out.append("%d attached rows carry no cc_session_id: counted as not followed" % ns)
    out.append("LIMIT: outcome 'attached' means the attachment was built and logged, not that the agent "
               "saw it: a withheld search_by_description result still logs 'attached'. 'followed' is a "
               "proxy: a later call named a file the attachment listed and the grep did not show. "
               "grep_files_json is capped at GREP_FILES_CAP (50) files, so a shown hit past the cap "
               "can count as new.")
    return "\n".join(out)


def live_error_text(e):
    """One line for an sqlite3.OperationalError of the live query: a missing table or another failure."""
    if "no such table: concept_searches" in str(e):
        return "usage.db has no concept_searches table (%s): 0 attached" % e
    return "could not read usage.db (%s): no numbers" % e


def live(args):
    root = project_root()
    path = os.path.join(root, ".codescout", "usage.db")
    if not os.path.exists(path):
        text = "no usage.db at %s: 0 attached" % path
    else:
        conn = sqlite3.connect("file:%s?mode=ro" % path, uri=True)
        try:
            text = live_report(conn, root, args.days, args.k)
        except sqlite3.OperationalError as e:
            text = live_error_text(e)
        finally:
            conn.close()
    print(text)
    return text


def live_self_test():
    root = "/proj"
    c = sqlite3.connect(":memory:")
    c.executescript(
        "create table tool_calls (id integer primary key, tool_name text, input_json text, cc_session_id text);"
        "create table concept_searches (id integer primary key autoincrement,"
        " called_at text default (strftime('%Y-%m-%d %H:%M:%f','now')), tool_call_id integer, source text,"
        " outcome text, hits_json text, grep_files_json text, attached_bytes integer);")
    def tc(i, tool, inp, sid="S1"):
        c.execute("insert into tool_calls values (?,?,?,?)", (i, tool, json.dumps(inp), sid))
    def cs(tcid, source, outcome, hits, grep, nbytes):
        c.execute("insert into concept_searches (tool_call_id, source, outcome, hits_json, grep_files_json,"
                  " attached_bytes) values (?,?,?,?,?,?)",
                  (tcid, source, outcome, json.dumps([{"path": h} for h in hits]), json.dumps(grep), nbytes))
    # A (id 1): attached [a.rs, b.rs], grep showed b.rs; the agent opens a.rs next: followed
    tc(1, "grep", {"pattern": "x"}); tc(2, "read_file", {"path": "a.rs"})
    cs(1, "mcp_grep", "attached", ["a.rs", "b.rs"], ["b.rs"], 400)
    # B (id 3): attached [c.rs]; the agent opens only b.rs and a file of another session: not followed
    tc(3, "grep", {"pattern": "y"}); tc(4, "read_file", {"path": "b.rs"})
    tc(5, "read_file", {"file_path": "/proj/c.rs"}, "S2")
    cs(3, "run_command", "attached", ["c.rs"], [], 200)
    # C: a row of another outcome counts only in the outcome tally
    cs(3, "run_command", "no_hits", [], [], 0)
    # D (id 6): the only attached file is one the grep showed: opening it is not a follow
    tc(6, "grep", {"pattern": "z"}, "S3"); tc(7, "read_file", {"path": "d.rs"}, "S3")
    cs(6, "mcp_grep", "attached", ["d.rs"], ["d.rs"], 100)
    # E (id 8): the agent opens the new file through input.file_path: followed
    tc(8, "grep", {"pattern": "w"}, "S4"); tc(9, "read_file", {"file_path": "/proj/e.rs"}, "S4")
    cs(8, "mcp_grep", "attached", ["e.rs"], [], 100)
    # F (id 10): no session id: never followed, and reported as such
    tc(10, "grep", {"pattern": "v"}, None)
    cs(10, "run_command", "attached", ["f.rs"], [], 100)
    outs, att = live_stats(c, root, 14, 5)
    assert outs == {"attached": 5, "no_hits": 1}, outs
    assert [(r["source"], r["followed"], r["no_session"]) for r in att] == [
        ("mcp_grep", True, False), ("run_command", False, False), ("mcp_grep", False, False),
        ("mcp_grep", True, False), ("run_command", False, True)], att
    text = live_report(c, root, 14, 5)
    assert "all: 5 attached, 2 followed" in text and "mean attached_bytes 200" in text, text
    assert "1 attached rows carry no cc_session_id" in text, text
    assert "withheld" in text and "GREP_FILES_CAP" in text
    # an error other than a missing table is not reported as one
    assert "no concept_searches table" in live_error_text(sqlite3.OperationalError("no such table: concept_searches"))
    assert "no concept_searches table" not in live_error_text(sqlite3.OperationalError("database is locked"))
    # K bounds the window: with K=0 nothing is followed
    assert sum(r["followed"] for r in live_stats(c, root, 14, 0)[1]) == 0
    # zero rows: a clean line, no failure
    c.execute("delete from concept_searches")
    assert "0 attached" in live_report(c, root, 14, 5)


def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Calibration probe of the concept-grep search: replay recorded greps through the "
        "real detector and search, label each by what the agent opened next. See the module docstring.")
    ap.add_argument("mode", nargs="?", choices=["simulate", "live"])
    ap.add_argument("--self-test", action="store_true", help="run the label/dedup fixture and exit")
    ap.add_argument("--days", type=int, default=None, help="window in days (simulate 30, live 14)")
    ap.add_argument("--k", type=int, default=5, help="next K calls that count as 'opened next'")
    ap.add_argument("--sample", type=int, default=500, help="vetoed/low-score events searched anyway")
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--max-events", type=int, default=0, help="quick run: a seeded random subset of N events")
    ap.add_argument("--cache", help="directory for the replay's stderr log (and scratch files)")
    ap.add_argument("--out", help="also write the report to this file")
    args = ap.parse_args(argv)
    if args.self_test:
        self_test()
        return 0
    if args.mode is None:
        ap.error("give `simulate`, `live` or --self-test")
    if args.mode == "live":
        args.days = args.days or 14
        live(args)
        return 0
    args.days = args.days or 30
    text = simulate(args)
    if args.out:
        with open(args.out, "w") as f:
            f.write(text + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
