#!/usr/bin/env python3
"""Re-measure `call:box` grammar refusal classes (FR-19) and `default_kind` adds across `usage.db`.

Isolates real interactive agent sessions from automated external polling loops, companion hooks,
and unattributed null-session CLI runs by default (`cc_session_id` non-empty, no `input_json.caller`,
and `client_name` in `{NULL, 'door', 'door:<harness>'}` excluding `'door:hook*'`). Pass
`--all-callers` to reproduce the unfiltered all-callers query alongside the excluded breakdown.

Usage:
    python3 scripts/measure_box_refusals.py [--mode both|fr19|default-kind]
                                            [--db PATH]... [--work-dir DIR]
                                            [--since 'YYYY-MM-DD[ HH:MM[:SS]]']
                                            [--until 'YYYY-MM-DD[ HH:MM[:SS]]']
                                            [--days N]
                                            [--exclude-client NAME]...
                                            [--exclude-session ID]...
                                            [--all-callers] [--json]
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import datetime
import json
import os
from pathlib import Path
import re
import sqlite3
import sys

ERROR_OUTCOMES = ("error", "recoverable_error")

# FR-19's six grammar refusal classes, including the two text-form refusal strings added in 7ad7148e4.
FR19_CLASSES: tuple[tuple[str, tuple[str, ...]], ...] = (
    (
        "text-form",
        (
            "needs a field and a source",
            "not the field",
            "has no source",
            "could be a file or the text itself",
        ),
    ),
    ("no-such-verb", ("has no verb", "is not a verb of")),
    ("status-word", ("is not a status that box",)),
    ("not-a-key", ("is not a key of",)),
    ("kind-missing", ("no entry kind was given",)),
    ("not-a-flag", ("is not a flag of",)),
)

DEFAULT_KIND_NOTE_SUBSTR = "no kind was given; filed as"
KIND_MISSING_SUBSTR = "no entry kind was given"
STATUS_WORD_SUBSTR = "is not a status that box"
LIVE_PROBE_SUBSTR = "live probe of"
AGENT_DOOR_CLIENTS = frozenset({"door", "door:claude-code", "door:codex", "door:agy"})
_TRUNCATED_JSON_KIND_RE = re.compile(
    r'"(?:entry_)?kind"\s*:\s*"([^"\\]*(?:\\.[^"\\]*)*)"'
)
_SINGLE_VALUE_ADD_FLAGS = frozenset({"--title", "--status", "--tag", "--anchor", "--attach"})


def parse_utc_timestamp(raw: str) -> str:
    """Normalize a UTC date or timestamp string to `'YYYY-MM-DD HH:MM:SS'`."""
    cleaned = raw.strip().replace("T", " ").rstrip("Z")
    for fmt in ("%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%d"):
        try:
            dt = datetime.datetime.strptime(cleaned, fmt)
            return dt.strftime("%Y-%m-%d %H:%M:%S")
        except ValueError:
            continue
    raise ValueError(
        f"invalid UTC timestamp {raw!r}: expected YYYY-MM-DD or 'YYYY-MM-DD HH:MM[:SS]'"
    )


def discover_dbs(work_dir: Path, max_depth: int = 4) -> list[Path]:
    """Find every `*/.codescout/usage.db` below `work_dir`, deduplicated by realpath and sorted."""
    if not work_dir.is_dir():
        return []
    skip = {"target", "node_modules", "build", "dist", "vendor", "out"}
    found: list[Path] = []
    seen: set[Path] = set()
    base_depth = len(work_dir.parts)
    for root, dirs, files in os.walk(work_dir):
        p = Path(root)
        if p.name == ".codescout":
            dirs[:] = []
            if "usage.db" in files:
                candidate = p / "usage.db"
                try:
                    real = candidate.resolve()
                except OSError:
                    continue
                if real not in seen and candidate.is_file():
                    seen.add(real)
                    found.append(candidate)
            continue
        depth = len(p.parts) - base_depth
        if depth >= max_depth:
            dirs[:] = [d for d in dirs if d == ".codescout"]
        else:
            dirs[:] = [
                d
                for d in dirs
                if d == ".codescout" or (not d.startswith(".") and d not in skip)
            ]
    return sorted(found, key=lambda p: str(p))


def project_label(db_path: Path) -> str:
    """Human-readable project root label for a `<project>/.codescout/usage.db` path."""
    resolved = db_path.resolve()
    if resolved.parent.name == ".codescout":
        return str(resolved.parent.parent)
    return str(resolved)


def root_session_id(cc_session_id: str | None) -> str | None:
    if not cc_session_id:
        return None
    trimmed = cc_session_id.strip()
    if not trimmed:
        return None
    return trimmed.split("/", 1)[0]


def parse_json_dict(raw: str | None) -> dict | None:
    if not raw:
        return None
    try:
        parsed = json.loads(raw)
    except (TypeError, ValueError):
        return None
    return parsed if isinstance(parsed, dict) else None


def extract_notes(output_json: str | None) -> list[str]:
    """Extract `note:` lines stored in `call:box` `output_json` (`{"notes": [...]}`), falling back
    to `preview` when an older `--json` box write stored `"notes"` only inside JSON `preview`."""
    data = parse_json_dict(output_json)
    if data is None:
        return []
    notes = data.get("notes")
    if isinstance(notes, list):
        extracted = [n for n in notes if isinstance(n, str)]
        if extracted:
            return extracted
    preview = data.get("preview")
    if isinstance(preview, str) and preview.lstrip().startswith("{"):
        preview_obj = parse_json_dict(preview)
        if preview_obj is not None and isinstance(preview_obj.get("notes"), list):
            return [n for n in preview_obj["notes"] if isinstance(n, str)]
    return []


def classify_repair_note(note: str) -> str | None:
    """Return the grammar/leniency repair bucket for a `call:box` note, or `None` for informational
    non-repair notes (e.g. `find` multi-word search fallback, multi-pair `--old/--new` count)."""
    if DEFAULT_KIND_NOTE_SUBSTR in note:
        return "default_kind"
    if note.startswith("took the kind `"):
        return "promote_source_kind"
    if note.startswith("read the status `"):
        return "status_alias"
    if (
        note.startswith("read `--text")
        or note.startswith("read `body` as `reason`")
        or note.startswith("read the words after the ")
    ):
        return "text_form"
    if (
        note.startswith("moved `")
        or note.startswith("read `--field ")
        or note.startswith("read `--revisit_")
    ):
        return "field_key"
    if note.startswith("read `"):
        return "verb_or_alias"
    if (
        note.startswith("ignored ")
        or "was given twice; used the last" in note
        or "had no value; ignored" in note
        or "applies to `--attach`" in note
        or note.startswith("carried ")
    ):
        return "flag_leniency"
    return None


def classify_fr19_error(error_msg: str | None) -> str | None:
    """Return the first matching FR-19 grammar refusal class for `error_msg`, or `None`."""
    if not error_msg:
        return None
    for cls_name, needles in FR19_CLASSES:
        if any(needle in error_msg for needle in needles):
            return cls_name
    return None


def args_have_explicit_kind(args: object) -> bool:
    """Whether `call:box` `input_json.args` explicitly specifies `--kind` or inline JSON kind."""
    if not isinstance(args, list):
        return False
    i = 0
    n = len(args)
    while i < n:
        item = args[i]
        if not isinstance(item, str):
            i += 1
            continue
        if item == "--kind" or item.startswith("--kind="):
            return True
        if item in _SINGLE_VALUE_ADD_FLAGS:
            i += 2 if (i + 1 < n and isinstance(args[i + 1], str) and not args[i + 1].startswith("--")) else 1
            continue
        if item == "--text":
            # `--text FIELD SOURCE` or `--text <lone>`: skip non-flag arguments consumed by `--text`.
            step = 1
            if i + 1 < n and isinstance(args[i + 1], str) and not args[i + 1].startswith("--"):
                step = 2
                if (
                    i + 2 < n
                    and isinstance(args[i + 2], str)
                    and not args[i + 2].startswith("--")
                    and not args[i + 2].lstrip().startswith("{")
                ):
                    step = 3
            i += step
            continue
        stripped = item.strip()
        if stripped.startswith("{"):
            obj = parse_json_dict(stripped)
            if obj is not None:
                for key in ("kind", "entry_kind"):
                    val = obj.get(key)
                    if isinstance(val, str) and val.strip():
                        return True
            elif stripped.endswith("…"):
                # `door::capped_args` clips >1,000-char inline JSON args with a trailing `…`.
                for m in _TRUNCATED_JSON_KIND_RE.finditer(stripped):
                    if m.group(1).strip():
                        return True
        i += 1
    return False


def classify_non_agent_reason(
    cc_session_id: str | None,
    client_name: str | None,
    input_data: dict | None,
    exclude_clients: set[str],
) -> str | None:
    """Return why a `call:box` row is NOT an interactive agent call, or `None` when it is one.

    Checked in deterministic attribution order so an external consumer setting `CODESCOUT_CLIENT`
    is attributed to `external_client` whether or not its environment carried a session id, and
    only the explicit native harness allowlist (`AGENT_DOOR_CLIENTS`) counts as an agent door.
    """
    if client_name and client_name in exclude_clients:
        return "excluded_client"
    if client_name is not None and client_name != "door" and not client_name.startswith("door:"):
        return "external_client"
    if (input_data and input_data.get("caller")) or (
        client_name is not None
        and (client_name.startswith("door:hook") or client_name.startswith("door:caller:"))
    ):
        return "hook_caller"
    if client_name is not None and client_name not in AGENT_DOOR_CLIENTS:
        return "external_client"
    if root_session_id(cc_session_id) is None:
        return "null_session"
    return None


def measure_databases(
    dbs: list[Path],
    *,
    since: str,
    until: str | None = None,
    agents_only: bool = True,
    exclude_clients: set[str] | None = None,
    exclude_sessions: set[str] | None = None,
) -> dict:
    """Scan `dbs` read-only over `[since, until)` and compute FR-19 + `default_kind` metrics."""
    exclude_clients = exclude_clients or set()
    exclude_sessions = exclude_sessions or set()

    excluded = {
        "live_probe": 0,
        "external_client": 0,
        "excluded_client": 0,
        "hook_caller": 0,
        "null_session": 0,
        "excluded_session": 0,
        "by_client": Counter(),
    }
    unreadable_dbs: list[dict] = []

    total_box_calls = 0
    failed_box_calls = 0
    success_box_calls = 0
    success_with_output_json = 0
    success_without_output_json = 0
    calls_with_repair_notes = 0
    total_repair_notes = 0
    informational_notes = 0
    repair_note_kinds: Counter[str] = Counter()
    projects_with_calls = 0
    distinct_agent_roots: set[str] = set()
    counted_by_client: Counter[str] = Counter()

    class_calls: Counter[str] = Counter()
    class_project_sessions: dict[str, dict[str, set[str]]] = {
        cls_name: defaultdict(set) for cls_name, _ in FR19_CLASSES
    }
    class_root_sessions: dict[str, set[str]] = {
        cls_name: set() for cls_name, _ in FR19_CLASSES
    }
    class_by_project: dict[str, Counter[str]] = {
        cls_name: Counter() for cls_name, _ in FR19_CLASSES
    }

    mcp_memory_box_calls = 0
    mcp_memory_status_refusals = 0
    mcp_memory_refusal_projects: Counter[str] = Counter()

    # `default_kind` counters (collection `add` vs `scratch add`).
    scratch_adds = 0
    collection_adds = 0
    explicit_kind_adds = 0
    kindless_args_adds = 0
    filed_via_default_kind = 0
    filed_default_kind_by_box: Counter[str] = Counter()
    filed_default_kind_roots: set[str] = set()
    refused_no_entry_kind = 0
    refused_no_kind_by_box: Counter[str] = Counter()
    refused_no_kind_roots: set[str] = set()
    kindless_succeeded_without_output_json = 0
    kindless_succeeded_single_or_stdin = 0

    for db_path in dbs:
        proj = project_label(db_path)
        try:
            conn = sqlite3.connect(f"file:{db_path.resolve()}?mode=ro", uri=True)
            conn.row_factory = sqlite3.Row
            have = {r[1] for r in conn.execute("PRAGMA table_info(tool_calls)")}
            if not {"tool_name", "called_at", "outcome"} <= have:
                conn.close()
                unreadable_dbs.append({"db": str(db_path), "reason": "missing required tool_calls columns"})
                continue

            need_output = (
                "tool_name = 'call:box' AND outcome = 'success' AND cc_session_id IS NOT NULL AND cc_session_id <> ''"
                if agents_only
                else "tool_name = 'call:box' AND outcome = 'success'"
            )
            output_expr = (
                f"CASE WHEN {need_output} THEN output_json END AS output_json"
                if "output_json" in have
                else "NULL AS output_json"
            )
            opt_cols = [
                col if col in have else f"NULL AS {col}"
                for col in ("input_json", "error_msg", "cc_session_id", "client_name")
            ]
            where = "called_at >= ? AND tool_name IN ('call:box', 'memory')"
            params: list[str] = [since]
            if until is not None:
                where += " AND called_at < ?"
                params.append(until)
            rows = conn.execute(
                f"SELECT tool_name, called_at, outcome, {output_expr}, {', '.join(opt_cols)} "
                f"FROM tool_calls WHERE {where}",
                params,
            ).fetchall()
            conn.close()
        except sqlite3.Error as exc:
            unreadable_dbs.append({"db": str(db_path), "reason": str(exc)})
            continue

        proj_had_box_call = False
        for r in rows:
            tool = r["tool_name"]
            raw_input = r["input_json"]
            input_data = parse_json_dict(raw_input)
            cc_sid = r["cc_session_id"]
            root_sid = root_session_id(cc_sid)

            if tool == "memory":
                if root_sid and root_sid in exclude_sessions:
                    continue
                if r["client_name"] and r["client_name"] in exclude_clients:
                    continue
                if input_data is not None and input_data.get("box") is not None:
                    mcp_memory_box_calls += 1
                    err = r["error_msg"] or ""
                    if r["outcome"] in ERROR_OUTCOMES and STATUS_WORD_SUBSTR in err:
                        mcp_memory_status_refusals += 1
                        mcp_memory_refusal_projects[proj] += 1
                continue

            # `tool == 'call:box'`
            if raw_input and LIVE_PROBE_SUBSTR in raw_input:
                excluded["live_probe"] += 1
                continue

            if root_sid and root_sid in exclude_sessions:
                excluded["excluded_session"] += 1
                continue

            client_name = r["client_name"]
            if client_name and client_name in exclude_clients:
                excluded["excluded_client"] += 1
                excluded["by_client"][client_name] += 1
                continue

            non_agent = classify_non_agent_reason(cc_sid, client_name, input_data, exclude_clients)
            if agents_only and non_agent is not None:
                excluded[non_agent] += 1
                excluded["by_client"][client_name or "<null>"] += 1
                continue

            proj_had_box_call = True
            total_box_calls += 1
            counted_by_client[client_name or "<null>"] += 1
            if root_sid:
                distinct_agent_roots.add(root_sid)

            outcome = r["outcome"]
            error_msg = r["error_msg"]
            output_json = r["output_json"]
            notes = extract_notes(output_json)

            if outcome in ERROR_OUTCOMES and error_msg is not None:
                failed_box_calls += 1
                cls_name = classify_fr19_error(error_msg)
                if cls_name is not None:
                    class_calls[cls_name] += 1
                    class_by_project[cls_name][proj] += 1
                    if cc_sid and cc_sid.strip():
                        class_project_sessions[cls_name][proj].add(cc_sid.strip())
                    if root_sid:
                        class_root_sessions[cls_name].add(root_sid)
            elif outcome == "success":
                success_box_calls += 1
                if output_json is not None and output_json != "":
                    success_with_output_json += 1
                else:
                    success_without_output_json += 1
                if notes:
                    call_had_repair = False
                    for note in notes:
                        bucket = classify_repair_note(note)
                        if bucket is not None:
                            call_had_repair = True
                            total_repair_notes += 1
                            repair_note_kinds[bucket] += 1
                        else:
                            informational_notes += 1
                    if call_had_repair:
                        calls_with_repair_notes += 1

            # `default_kind` analysis for `box ... add`.
            verb = input_data.get("verb") if input_data else None
            if verb == "add":
                box_key = input_data.get("key") if input_data else None
                tag = input_data.get("tag") if input_data else None
                if tag == "scratchpad" or box_key == "scratch":
                    scratch_adds += 1
                    continue
                collection_adds += 1
                box_label = str(box_key) if box_key is not None else "<root>"
                explicit_kind = args_have_explicit_kind(input_data.get("args") if input_data else None)
                if explicit_kind:
                    explicit_kind_adds += 1
                else:
                    kindless_args_adds += 1

                used_default_kind = any(DEFAULT_KIND_NOTE_SUBSTR in n for n in notes)
                refused_kind = (
                    outcome in ERROR_OUTCOMES
                    and error_msg is not None
                    and KIND_MISSING_SUBSTR in error_msg
                )
                if used_default_kind:
                    filed_via_default_kind += 1
                    filed_default_kind_by_box[box_label] += 1
                    if root_sid:
                        filed_default_kind_roots.add(root_sid)
                elif refused_kind:
                    refused_no_entry_kind += 1
                    refused_no_kind_by_box[box_label] += 1
                    if root_sid:
                        refused_no_kind_roots.add(root_sid)
                elif not explicit_kind and outcome == "success":
                    if output_json is None or output_json == "":
                        kindless_succeeded_without_output_json += 1
                    else:
                        kindless_succeeded_single_or_stdin += 1

        if proj_had_box_call:
            projects_with_calls += 1

    grammar_total = sum(class_calls.values())
    fr19_table = []
    for cls_name, _ in FR19_CLASSES:
        fr19_table.append(
            {
                "class": cls_name,
                "calls": class_calls[cls_name],
                "sessions_summed_per_project": sum(
                    len(sids) for sids in class_project_sessions[cls_name].values()
                ),
                "distinct_root_sessions": len(class_root_sessions[cls_name]),
                "by_project": dict(class_by_project[cls_name].most_common()),
            }
        )

    return {
        "window": {"since": since, "until": until},
        "filter": {
            "agents_only": agents_only,
            "exclude_clients": sorted(exclude_clients),
            "exclude_sessions": sorted(exclude_sessions),
        },
        "projects_scanned": len(dbs),
        "projects_with_calls": projects_with_calls,
        "unreadable_dbs": unreadable_dbs,
        "excluded": {
            "live_probe": excluded["live_probe"],
            "external_client": excluded["external_client"],
            "excluded_client": excluded["excluded_client"],
            "hook_caller": excluded["hook_caller"],
            "null_session": excluded["null_session"],
            "excluded_session": excluded["excluded_session"],
            "by_client": dict(excluded["by_client"].most_common()),
        },
        "counted_by_client": dict(counted_by_client.most_common()),
        "fr19": {
            "total_box_calls": total_box_calls,
            "distinct_root_sessions": len(distinct_agent_roots),
            "failed_box_calls": failed_box_calls,
            "grammar_refusals": grammar_total,
            "pct_of_failed": round(100.0 * grammar_total / failed_box_calls, 2)
            if failed_box_calls
            else 0.0,
            "pct_of_calls": round(100.0 * grammar_total / total_box_calls, 4)
            if total_box_calls
            else 0.0,
            "classes": fr19_table,
            "repairs": {
                "success_box_calls": success_box_calls,
                "success_with_output_json": success_with_output_json,
                "success_without_output_json": success_without_output_json,
                "calls_with_repair_notes": calls_with_repair_notes,
                "total_repair_notes": total_repair_notes,
                "informational_notes": informational_notes,
                "by_kind": dict(repair_note_kinds),
            },
            "mcp_memory_box": {
                "calls": mcp_memory_box_calls,
                "status_word_refusals": mcp_memory_status_refusals,
                "projects_with_status_word_refusals": len(mcp_memory_refusal_projects),
                "by_project": dict(mcp_memory_refusal_projects.most_common()),
            },
        },
        "default_kind": {
            "collection_adds": collection_adds,
            "scratch_adds_excluded": scratch_adds,
            "explicit_kind_in_args": explicit_kind_adds,
            "kindless_in_args": kindless_args_adds,
            "filed_via_default_kind": filed_via_default_kind,
            "filed_via_default_kind_sessions": len(filed_default_kind_roots),
            "filed_by_box": dict(filed_default_kind_by_box.most_common()),
            "refused_no_entry_kind": refused_no_entry_kind,
            "refused_no_entry_kind_sessions": len(refused_no_kind_roots),
            "refused_by_box": dict(refused_no_kind_by_box.most_common()),
            "kindless_succeeded_without_output_json": kindless_succeeded_without_output_json,
            "kindless_succeeded_single_kind_or_stdin": kindless_succeeded_single_or_stdin,
        },
    }


def format_report(report: dict, mode: str) -> str:
    w = report["window"]
    flt = report["filter"]
    ex = report["excluded"]
    lines = [
        f"Window: {w['since']} .. {w['until'] or 'now'} (UTC)",
        f"Projects scanned: {report['projects_scanned']} (with counted call:box rows: {report['projects_with_calls']})",
        f"Filter: agents_only={flt['agents_only']}"
        + (f", exclude_clients={flt['exclude_clients']}" if flt["exclude_clients"] else "")
        + (f", exclude_sessions={flt['exclude_sessions']}" if flt["exclude_sessions"] else ""),
        (
            "Excluded call:box rows: "
            f"null_session={ex['null_session']}, external_client={ex['external_client']}, "
            f"hook_caller={ex['hook_caller']}, excluded_client={ex['excluded_client']}, "
            f"excluded_session={ex['excluded_session']}, live_probe={ex['live_probe']}"
        ),
    ]
    if ex["by_client"]:
        by_c = ", ".join(f"{k}: {v}" for k, v in ex["by_client"].items())
        lines.append(f"Excluded by client_name: {by_c}")
    if report["counted_by_client"]:
        cnt_c = ", ".join(f"{k}: {v}" for k, v in report["counted_by_client"].items())
        lines.append(f"Counted by client_name: {cnt_c}")

    if mode in ("both", "fr19"):
        fr = report["fr19"]
        lines += [
            "",
            "=== FR-19: call:box grammar refusal classes ===",
            (
                f"Counted call:box rows: {fr['total_box_calls']} across {fr['distinct_root_sessions']} root sessions; "
                f"failed: {fr['failed_box_calls']}; grammar refusals: {fr['grammar_refusals']} "
                f"({fr['pct_of_failed']}% of failed, {fr['pct_of_calls']}% of calls)"
            ),
            f"{'class':<16}{'calls':>8}{'sessions(proj-sum)':>20}{'root-sessions':>15}",
        ]
        for row in fr["classes"]:
            lines.append(
                f"{row['class']:<16}{row['calls']:>8}{row['sessions_summed_per_project']:>20}"
                f"{row['distinct_root_sessions']:>15}"
            )
        rep = fr["repairs"]
        lines += [
            (
                f"Repairs (`output_json.notes`): {rep['calls_with_repair_notes']} calls "
                f"({rep['total_repair_notes']} repair notes: {rep['by_kind']}; "
                f"{rep['informational_notes']} non-repair informational notes excluded) out of "
                f"{rep['success_with_output_json']} successes with output_json "
                f"({rep['success_without_output_json']} successes predated output_json)"
            ),
            (
                f"MCP `memory(box=...)`: {fr['mcp_memory_box']['calls']} calls, "
                f"{fr['mcp_memory_box']['status_word_refusals']} status-word refusals across "
                f"{fr['mcp_memory_box']['projects_with_status_word_refusals']} project(s)"
            ),
        ]

    if mode in ("both", "default-kind"):
        dk = report["default_kind"]
        lines += [
            "",
            "=== default_kind: collection `box ... add` calls ===",
            (
                f"Collection `add` calls: {dk['collection_adds']} "
                f"(scratch `add` excluded: {dk['scratch_adds_excluded']}); "
                f"explicit kind in args: {dk['explicit_kind_in_args']}; "
                f"no kind in args: {dk['kindless_in_args']}"
            ),
            (
                f"  filed via default_kind (`note: no kind was given; filed as ...`): "
                f"{dk['filed_via_default_kind']} ({dk['filed_via_default_kind_sessions']} root sessions) "
                f"by box: {dk['filed_by_box']}"
            ),
            (
                f"  refused (`no entry kind was given`): "
                f"{dk['refused_no_entry_kind']} ({dk['refused_no_entry_kind_sessions']} root sessions) "
                f"by box: {dk['refused_by_box']}"
            ),
            (
                f"  other kindless-args successes: "
                f"{dk['kindless_succeeded_single_kind_or_stdin']} single-kind/stdin-JSON with output_json, "
                f"{dk['kindless_succeeded_without_output_json']} without output_json (pre-2026-12-22 builds)"
            ),
        ]

    return "\n".join(lines)


def redact_text(text: str, tokens: list[str]) -> str:
    """Replace configured private tokens (case-insensitive word/segment boundaries) with `<private>`."""
    cleaned = [t.strip() for t in tokens if t and t.strip() and not t.strip().startswith("#")]
    if not cleaned:
        return text
    ordered = sorted(cleaned, key=len, reverse=True)
    pattern = re.compile(
        rf"(?<![A-Za-z0-9])(?:{'|'.join(re.escape(t) for t in ordered)})(?![A-Za-z0-9])",
        re.IGNORECASE,
    )
    return pattern.sub("<private>", text)


def load_private_tokens(repo_root: Path) -> list[str]:
    tok_file = repo_root / ".codescout" / "private-tokens.txt"
    if not tok_file.is_file():
        return []
    try:
        return tok_file.read_text(encoding="utf-8").splitlines()
    except OSError:
        return []


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--mode", choices=["both", "fr19", "default-kind"], default="both")
    ap.add_argument("--db", action="append", type=Path, default=[], help="explicit usage.db path (repeatable)")
    ap.add_argument(
        "--work-dir",
        type=Path,
        default=Path.home() / "work",
        help="root directory scanned for */.codescout/usage.db when --db is omitted (default: ~/work)",
    )
    window = ap.add_mutually_exclusive_group()
    window.add_argument("--since", metavar="UTC_TS", help="UTC start date or timestamp")
    window.add_argument("--days", type=int, default=None, help="window length in days before now (default: 7)")
    ap.add_argument("--until", metavar="UTC_TS", default=None, help="optional exclusive UTC end date or timestamp")
    ap.add_argument("--exclude-client", action="append", default=[], metavar="NAME")
    ap.add_argument("--exclude-session", action="append", default=[], metavar="ROOT_SID")
    ap.add_argument(
        "--all-callers",
        action="store_true",
        help="count null-session, hook, and external-client rows too (reproducing the raw unfiltered query)",
    )
    ap.add_argument(
        "--redact-private",
        action="store_true",
        help="mask tokens listed in .codescout/private-tokens.txt as <private> for public tracker paste",
    )
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)

    try:
        if args.since is not None:
            since = parse_utc_timestamp(args.since)
        else:
            days = 7 if args.days is None else args.days
            if days < 1:
                ap.error("--days must be >= 1")
            now = datetime.datetime.now(datetime.timezone.utc)
            since = (now - datetime.timedelta(days=days)).strftime("%Y-%m-%d %H:%M:%S")
        until = parse_utc_timestamp(args.until) if args.until is not None else None
    except ValueError as exc:
        ap.error(str(exc))
        return 2

    dbs = list(args.db) if args.db else discover_dbs(args.work_dir)
    if not dbs:
        print("ERROR: no usage.db files found", file=sys.stderr)
        return 1
    missing = [str(p) for p in dbs if not p.is_file()]
    if missing:
        print(f"ERROR: usage.db not found: {', '.join(missing)}", file=sys.stderr)
        return 1

    report = measure_databases(
        dbs,
        since=since,
        until=until,
        agents_only=not args.all_callers,
        exclude_clients=set(args.exclude_client),
        exclude_sessions=set(args.exclude_session),
    )
    rendered = json.dumps(report, indent=2) if args.json else format_report(report, args.mode)
    if args.redact_private:
        repo_root = Path(__file__).resolve().parents[1]
        rendered = redact_text(rendered, load_private_tokens(repo_root))
    print(rendered)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
