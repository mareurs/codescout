#!/usr/bin/env python3
"""Do main sessions still poll their background jobs before the wake? (BL-89)

    TX_DIR=<folder that holds tx.py> python3 wake_flow.py 2026-12-14..2026-12-19 2026-12-21..2026-12-26

Each argument is a range of whole days, both included, in Europe/Bucharest; a job belongs to the range that holds
the time of its start. Prints counts only: no command, path, session id or handle.

`tx` is the reader of the skill codescout-companion:transcripts-miner. It removes the copies that profiles, forks
and resumed sessions make. The measures are those of the two baseline scripts of 2026-11-10 (box knowledge/reference,
promoting-the-background-job-script-1-... and -script-2-...), in two versions:

- `original`: a wake is a `user` record with "Stop hook feedback", as in the baseline scripts.
- `all wakes`: also a wake that reached a working agent between two tool calls. Claude Code stores that one as an
  `attachment` record of type `queued_command`, which the baseline scripts do not read. It also takes a wake that is
  written before the answer of its own start, which happens when calls run in parallel.

Both count more jobs than the baseline scripts (see baseline_check.py): a handle that a restarted server gives out
again is a new job here, and there it replaces the older job; sessions in worktree folders and of every profile count;
copies of a record count once.
"""
import collections
import datetime as dt
import json
import os
import random
import re
import sys
from zoneinfo import ZoneInfo

sys.dont_write_bytecode = True
ZONE = ZoneInfo("Europe/Bucharest")
HANDLE = re.compile(r"@bg_[0-9a-f]+")
OUTPUT_ID = re.compile(r'output_id\\?"\s*:\s*\\?"(@bg_[0-9a-f]+)')
WAKE = re.compile(r"codescout background job (@bg_[0-9a-f]+) (ended|is still running)")
LOST = re.compile(r"codescout server that ran (@bg_[0-9a-f]+) has ended|background job (@bg_[0-9a-f]+): its record file vanished")
SLEEP = re.compile(r"(^|[;&|\s])sleep\s+\d|tail\s+--pid")
SECONDS = re.compile(r"(?:^|[;&|\s])sleep\s+(\d+(?:\.\d+)?)([smh]?)")
LOOP = re.compile(r"\b(until|while)\b.*\bsleep\b", re.S)
UNIT = {"": 1, "s": 1, "m": 60, "h": 3600}
LONG = 10  # seconds; a shorter sleep is mostly a pause after `kill` or a start, not a wait for a job
MARKING = re.compile(r"annotator|operator-review|operator-labeling")  # skills that a marking session loads
RUN = "mcp__codescout__run_command"


def text(content, results=True):
    """The text of a message; with results=False without what tools answered, which can quote another session."""
    if isinstance(content, str):
        return content
    out = []
    for block in content or []:
        if isinstance(block, dict) and block.get("type") == "text":
            out.append(block.get("text") or "")
        elif results and isinstance(block, dict) and block.get("type") == "tool_result":
            out.append(text(block.get("content")))
    return "\n".join(out)


def moment(record):
    return dt.datetime.fromisoformat(record["timestamp"].replace("Z", "+00:00"))


def events_of(records):
    """The events of one main conversation, and the times of the starts whose answer names no handle.

    The records stay in the order of the file. A wake that waits for a working agent carries the time when it was
    queued, up to 85 s before the agent saw it: sorted by time, it would come before calls made without it.
    """
    out, starts, seen, answered, paired = [], {}, set(), set(), set()
    for record in records:
        when = moment(record)
        message = record.get("message") if isinstance(record.get("message"), dict) else {}
        content = message.get("content")
        blocks = [b for b in content if isinstance(b, dict)] if isinstance(content, list) else []
        if record.get("type") == "assistant":
            for block in blocks:
                if block.get("type") != "tool_use" or block.get("id") in seen:
                    continue
                seen.add(block.get("id"))
                given = block.get("input") if isinstance(block.get("input"), dict) else {}
                command = str(given.get("command") or "")
                if block.get("name") == RUN and given.get("run_in_background") in (True, "true"):
                    starts[block["id"]] = when
                else:
                    out.append({"kind": "call", "id": block.get("id"), "when": when, "name": block.get("name"), "command": command,
                                "in_command": HANDLE.findall(command),
                                "handles": HANDLE.findall(command) + HANDLE.findall(str(given.get("path") or ""))})
        elif record.get("type") == "user":
            for block in blocks:
                tid = block.get("tool_use_id")
                if block.get("type") == "tool_result" and tid in starts and tid not in answered:
                    answered.add(tid)
                    found = OUTPUT_ID.search(text([block]))
                    if found:
                        paired.add(tid)
                        out.append({"kind": "start", "id": tid, "when": starts[tid], "handle": found[1]})
            said = text(content)
            if "Stop hook feedback" in said:
                out += [{"kind": "wake", "when": when, "handle": w[1], "what": w[2], "idle": True} for w in WAKE.finditer(said)]
            out += lost(text(content, results=False), when)
        elif record.get("type") == "attachment" and isinstance(record.get("attachment"), dict):
            attachment = record["attachment"]
            if attachment.get("type") == "queued_command":
                said = text(attachment.get("prompt"))
                if "Stop hook feedback" in said:
                    out += [{"kind": "wake", "when": when, "handle": w[1], "what": w[2], "idle": False} for w in WAKE.finditer(said)]
                out += lost(said, when)
            elif attachment.get("type") == "hook_additional_context":
                said = json.dumps(attachment.get("content"), ensure_ascii=False)
                if "No end wake reached this session" in said:
                    out += [{"kind": "notice", "when": when, "handle": h} for h in set(HANDLE.findall(said))]
    return out, [when for tid, when in starts.items() if tid not in paired]


def lost(said, when):
    return [{"kind": "lost", "when": when, "handle": w[1] or w[2]} for w in LOST.finditer(said)]


def jobs_of(events, all_wakes):
    """One dict per started job. A handle that a restarted server gives out again starts a new job."""
    live, done, ahead, index = {}, [], {}, 0
    for event in events:
        kind, job = event["kind"], live.get(event.get("handle"))
        index += kind in ("start", "call") or kind == "wake" and (event["idle"] or all_wakes)
        if kind == "start":
            if job:
                done.append(job)
            live[event["handle"]] = {"when": event["when"], "index": index, "woke": None, "running": False, "reads": 0, "sleeps": 0, "waits": set(),
                                     "first": None, "missed": set(), "calls_after": 0, "longest": 0}
            wake = ahead.pop(event["handle"], None)
            if all_wakes and wake and wake["when"] >= event["when"]:
                live[event["handle"]].update(woke="idle" if wake["idle"] else "mid-turn", running=wake["what"] != "ended")
        elif kind == "wake":
            if job and not job["woke"] and (event["idle"] or all_wakes):
                job.update(woke="idle" if event["idle"] else "mid-turn", running=event["what"] != "ended")
            else:
                ahead[event["handle"]] = event
        elif kind in ("lost", "notice"):
            if job and not job["woke"]:
                job["missed"].add(kind)
        else:
            if event["handles"] and event["handles"][0] in live:
                job = live[event["handles"][0]]
                job["reads"] += not job["woke"]
            for handle in event["in_command"]:
                job = live.get(handle)
                if job and not job["woke"] and job["first"] is None:
                    job["first"] = (index - job["index"], (event["when"] - job["when"]).total_seconds())
            scheduled = event["name"] in ("Monitor", "ScheduleWakeup")
            waits = bool(SLEEP.search(event["command"])) + scheduled
            seconds = max([float(n) * UNIT[u] for n, u in SECONDS.findall(event["command"])], default=0)
            if scheduled or "tail --pid" in event["command"] or waits and LOOP.search(event["command"]):
                seconds = LONG
            for handle, job in live.items():
                if not job["woke"]:
                    job["sleeps"] += waits
                    if waits:
                        job["longest"] = max(job["longest"], seconds)
                        job["waits"].add("scheduled" if scheduled else "sleep, names this job" if handle in event["handles"]
                                         else "sleep, names another job" if event["handles"] else "sleep, names no job")
                    job["calls_after"] += 1
    return done + list(live.values())


def days(text_range):
    first, last = (dt.date.fromisoformat(d) for d in text_range.split(".."))
    start = dt.datetime.combine(first, dt.time(), ZONE)
    return start, dt.datetime.combine(last + dt.timedelta(days=1), dt.time(), ZONE)


def share(part, whole):
    return f"{part}/{whole} = {100 * part / whole:.1f}%" if whole else f"{part}/0"


def measure(jobs):
    n = len(jobs)
    firsts = sorted(j["first"][1] for j in jobs if j["first"])
    soon = sum(map(early, jobs))
    return [("woken", share(sum(bool(j["woke"]) for j in jobs), n)),
            ("clean flow: woken, no read or sleep first", share(sum(map(clean, jobs)), n)),
            ("woken first by \"is still running\", not by the end", share(sum(j["running"] for j in jobs), n)),
            (f"clean flow, sleeps under {LONG} s allowed", share(sum(map(clean_but_for_short_sleeps, jobs)), n)),
            ("read before the wake", share(sum(j["reads"] > 0 for j in jobs), n)),
            ("sleep, tail --pid, Monitor or ScheduleWakeup before the wake", share(sum(j["sleeps"] > 0 for j in jobs), n)),
            ("first read within 3 calls", f"{share(soon, n)}; per 523 starts: {523 * soon / n:.1f}" if n else "0"),
            ("median seconds to the first read", f"{firsts[len(firsts) // 2]:.0f} (n={len(firsts)})" if firsts else "none"),
            ("no wake", share(sum(not j["woke"] for j in jobs), n))]


def sessions(tx, since):
    """{session: records} of the main conversations of this repository, and why a session is left out."""
    found, out, attended = collections.defaultdict(list), {}, set()
    for record in tx.records(since=since, project=tx.repository()):
        if record.get("isSidechain") or not record.get("timestamp"):
            continue
        origin = record.get("forkedFrom")
        name = (origin.get("sessionId") if isinstance(origin, dict) else None) or record.get("sessionId")
        found[name].append(record)
        if record.get("entrypoint") != "sdk-cli":  # a few such records also occur inside interactive sessions
            attended.add(name)
        if record.get("type") == "assistant":
            for block in (record.get("message") or {}).get("content") or []:
                if isinstance(block, dict) and block.get("name") == "Skill" and MARKING.search(str(block.get("input"))):
                    out[name] = "marking"
    return found, {**{name: "headless (claude -p)" for name in found if name not in attended}, **out}


def clean(job):
    return bool(job["woke"]) and not job["reads"] and not job["sleeps"]


def clean_but_for_short_sleeps(job):
    return bool(job["woke"]) and not job["reads"] and job["longest"] < LONG


def early(job):
    return job["first"] is not None and job["first"][0] <= 3


def spread(per, test, draws=10000):
    """How far the rate depends on single sessions: without each session in turn, and a 95% bootstrap over sessions."""
    cells = [(sum(map(test, jobs)), len(jobs)) for jobs in per.values() if jobs]
    hits, total = (sum(c[i] for c in cells) for i in (0, 1))
    if len(cells) < 2:
        return "one session"
    without = sorted(100 * (hits - h) / (total - n) for h, n in cells)
    dice, rates = random.Random(89), []
    for _ in range(draws):
        drawn = dice.choices(cells, k=len(cells))
        rates.append(100 * sum(h for h, _ in drawn) / sum(n for _, n in drawn))
    rates.sort()
    return (f"without any one session {without[0]:.1f} to {without[-1]:.1f}%; "
            f"95% over sessions {rates[int(draws * .025)]:.1f} to {rates[int(draws * .975)]:.1f}%")


def main(ranges):
    sys.path.insert(0, os.environ["TX_DIR"])
    import tx
    windows = [(r, *days(r)) for r in ranges]
    found, left_out = sessions(tx, min(w[1] for w in windows))
    read = {name: events_of(records) for name, records in found.items()}
    print(f"reader version {tx.READER_VERSION}; {len(found)} main conversations; read at {dt.datetime.now(ZONE):%Y-%m-%d %H:%M %Z}")
    for label, start, end in windows:
        print(f"\n== {label} Europe/Bucharest ({start.astimezone(dt.timezone.utc):%m-%d %H:%M}Z to {end.astimezone(dt.timezone.utc):%m-%d %H:%M}Z)")
        inside = lambda job: start <= job["when"] < end
        for reason in sorted(set(left_out.values())):
            names = [n for n in read if left_out.get(n) == reason]
            count = sum(inside(j) for n in names for j in jobs_of(read[n][0], True))
            print(f"left out, {reason}: {count} paired starts")
        kept = [n for n in read if n not in left_out]
        print("starts with no handle in the answer, not paired:", sum(start <= t < end for n in kept for t in read[n][1]))
        for title, all_wakes in (("original", False), ("all wakes", True)):
            per = {n: [j for j in jobs_of(read[n][0], all_wakes) if inside(j)] for n in kept}
            jobs = [j for js in per.values() for j in js]
            print(f"-- {title}: {len(jobs)} paired starts in {sum(map(bool, per.values()))} sessions")
            for name, value in measure(jobs):
                print(f"   {name}: {value}")
            print("   clean flow,", spread(per, clean))
            print("   first read within 3 calls,", spread(per, early))
            print("   waits before the wake, jobs by kind:", dict(collections.Counter(w for j in jobs for w in j["waits"]).most_common()))
        print("   mid-turn wakes among them:", sum(j["woke"] == "mid-turn" for j in jobs))
        quiet = [j for j in jobs if not j["woke"]]
        print("   no wake, by what the session shows:", dict(collections.Counter(
            "server or record gone" if "lost" in j["missed"] else "missed-job notice later" if "notice" in j["missed"]
            else "no later call in the session" if not j["calls_after"] else "nothing" for j in quiet)))


if __name__ == "__main__":
    main(sys.argv[1:])
