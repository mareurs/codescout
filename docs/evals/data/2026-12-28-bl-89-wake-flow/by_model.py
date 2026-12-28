#!/usr/bin/env python3
"""Does polling go with the model or with the Claude Code version, and what follows a "still running" wake? (BL-89)

    TX_DIR=<folder that holds tx.py> python3 by_model.py 2026-11-28..2026-12-27

A job is polled when, before its first wake, the agent made a call that names the handle or that waits: a sleep of
10 s or more, a loop with sleep, `tail --pid`, `Monitor` or `ScheduleWakeup`. All wakes count, also mid-turn ones.
The model and the version are those of the call that started the job. Prints counts only.
"""
import collections
import datetime as dt
import os
import random
import sys

sys.dont_write_bytecode = True
import wake_flow as w

BANDS = ((60, "under 1 min"), (300, "1 to 5 min"), (900, "5 to 15 min"), (float("inf"), "15 min or more"))


def waits(call):
    if call["name"] in ("Monitor", "ScheduleWakeup") or "tail --pid" in call["command"]:
        return True
    seconds = [float(n) * w.UNIT[u] for n, u in w.SECONDS.findall(call["command"])]
    return bool(seconds) and (max(seconds) >= w.LONG or bool(w.LOOP.search(call["command"])))


def walk(events):
    """One dict per job: the calls before the first wake that poll it, and one segment per "still running" wake."""
    jobs, live, ahead = [], {}, {}
    for event in events:
        kind, handle = event["kind"], event.get("handle")
        if kind == "start":
            job = {"id": event["id"], "when": event["when"], "wakes": [], "calls": 0, "polls": 0, "waits": 0, "segments": []}
            jobs.append(job)
            live[handle] = job
            early = ahead.pop(handle, None)
            if early and early["when"] >= event["when"]:
                woken(job, early)
        elif kind == "wake":
            if handle in live and not ended(live[handle]):
                woken(live[handle], event)
            else:
                ahead[handle] = event
        elif kind == "call":
            waiting = waits(event)
            for handle, job in live.items():
                named = handle in event["handles"]
                if not job["wakes"]:
                    job["calls"] += 1
                    job["polls"] += named or waiting
                    job["waits"] += waiting
                elif not ended(job):
                    segment = job["segments"][-1]
                    segment["reads"] += named
                    segment["waits"] += waiting
    return jobs


def woken(job, wake):
    job["wakes"].append((wake["what"], wake["when"]))
    if wake["what"] != "ended":
        job["segments"].append({"reads": 0, "waits": 0})


def ended(job):
    return bool(job["wakes"]) and job["wakes"][-1][0] == "ended"


def family(model):
    return "5.6" if (model or "").endswith("-5-6") else "5.5" if (model or "").endswith("-5-5") else "other"


def band(job):
    if not job["wakes"]:
        return "no wake"
    seconds = (job["wakes"][0][1] - job["when"]).total_seconds()
    return next(name for limit, name in BANDS if seconds < limit)


def rate(jobs):
    polled = sum(j["polls"] > 0 for j in jobs)
    return f"{polled}/{len(jobs)} = {100 * polled / len(jobs):.0f}% in {len({j['session'] for j in jobs})} s." if jobs else "none"


def difference(jobs, draws=10000):
    """Polled share of 5.6 minus 5.5, in points, with a 95% range from a bootstrap over sessions."""
    cells = collections.defaultdict(lambda: [0, 0, 0, 0])
    for job in jobs:
        if job["family"] in ("5.5", "5.6"):
            at = 2 * (job["family"] == "5.6")
            cells[job["session"]][at] += job["polls"] > 0
            cells[job["session"]][at + 1] += 1

    def points(rows):
        a, n, b, m = map(sum, zip(*rows))
        return 100 * (b / m - a / n) if n and m else None

    rows = list(cells.values())
    if not rows or points(rows) is None:
        return "one side is empty"
    dice = random.Random(89)
    drawn = sorted(d for d in (points(dice.choices(rows, k=len(rows))) for _ in range(draws)) if d is not None)
    return f"{points(rows):+.0f} points, 95% over sessions {drawn[int(len(drawn) * .025)]:+.0f} to {drawn[int(len(drawn) * .975)]:+.0f}"


def table(title, jobs, key, by="family"):
    print(f"\n{title}")
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for job in jobs:
        groups[key(job)][job[by]].append(job)
    for name in sorted(groups, key=str):
        print(f"   {name}: " + "; ".join(f"{k} {rate(v)}" for k, v in sorted(groups[name].items(), key=lambda kv: str(kv[0]))))


def main(text_range):
    sys.path.insert(0, os.environ["TX_DIR"])
    import tx
    start, end = w.days(text_range)
    found, left_out = w.sessions(tx, start)
    jobs = []
    for number, (name, records) in enumerate(found.items()):
        if name in left_out:
            continue
        about = {}
        for record in records:
            message = record.get("message") if isinstance(record.get("message"), dict) else {}
            if record.get("type") == "assistant":
                for block in message.get("content") or []:
                    if isinstance(block, dict) and block.get("type") == "tool_use":
                        about.setdefault(block.get("id"), (message.get("model"), record.get("version")))
        for job in walk(w.events_of(records)[0]):
            if start <= job["when"] < end:
                model, version = about[job["id"]]
                jobs.append({**job, "session": number, "model": model, "family": family(model), "version": version})
    print(f"{text_range} Europe/Bucharest: {len(jobs)} jobs; polled {rate(jobs)}")
    table("By model", jobs, lambda j: j["family"], "model")
    table("By week (Monday)", jobs, lambda j: (lambda d: d - dt.timedelta(days=d.weekday()))(j["when"].astimezone(w.ZONE).date()))
    print(f"\nWhole period, a comparison added after the first results: 5.6 minus 5.5: {difference(jobs)}")
    for fam in ("5.5", "5.6"):
        group = [j for j in jobs if j["family"] == fam]
        print(f"   {fam}: {rate(group)}")
        if group:
            print(f"      waited {w.share(sum(j['waits'] > 0 for j in group), len(group))}; "
                  f"only read {w.share(sum(j['polls'] > 0 and not j['waits'] for j in group), len(group))}; "
                  f"made another call before the wake {w.share(sum(j['calls'] > j['polls'] for j in group), len(group))}")
            names = {j["session"] for j in group}
            print(f"      sessions that polled {len({j['session'] for j in group if j['polls']})}/{len(names)}; polled share "
                  f"{w.spread({n: [j for j in group if j['session'] == n] for n in names}, lambda j: j['polls'] > 0)}")
    new = [j["when"] for j in jobs if j["family"] == "5.6"]
    if new:
        both = [j for j in jobs if j["when"] >= min(new)]
        print(f"\nSince the first 5.6 start ({min(new).astimezone(w.ZONE):%Y-%m-%d}): 5.6 minus 5.5: {difference(both)}")
        for fam in ("5.5", "5.6"):
            print(f"   {fam}: {rate([j for j in both if j['family'] == fam])}")
        table("   by model", both, lambda j: j["family"], "model")
        table("   by version", both, lambda j: j["version"])
        table("   by time to the first wake", both, band)
        mixed = {j["session"] for j in jobs if j["family"] == "5.5"} & {j["session"] for j in jobs if j["family"] == "5.6"}
        table(f"   sessions that started jobs with both, whole period: {len(mixed)}", [j for j in jobs if j["session"] in mixed], lambda j: "all")
    table("Versions, 5.5 models, whole period", [j for j in jobs if j["family"] == "5.5"], lambda j: j["version"])

    running = [j for j in jobs if j["segments"]]
    print(f"\nAfter \"still running\": {len(running)} jobs, {sum(len(j['segments']) for j in running)} such wakes")
    for title, group in [("all", running)] + [(f, [j for j in running if j["family"] == f]) for f in ("5.5", "5.6")]:
        if group:
            pieces = [s for j in group for s in j["segments"]]
            print(f"   {title}: end wake came {w.share(sum(map(ended, group)), len(group))}; "
                  f"per wake: no read {sum(not s['reads'] for s in pieces)}, one {sum(s['reads'] == 1 for s in pieces)}, more {sum(s['reads'] > 1 for s in pieces)}; "
                  f"a wait after it {w.share(sum(s['waits'] > 0 for s in pieces), len(pieces))}; "
                  f"jobs with a second read or a wait {w.share(sum(any(s['reads'] > 1 or s['waits'] for s in j['segments']) for j in group), len(group))}")
    unread = [j for j in running if any(not s["reads"] for s in j["segments"])]
    print(f"   jobs with a \"still running\" wake that no read followed: {len(unread)}; end wake came all the same: {sum(map(ended, unread))}")


if __name__ == "__main__":
    main(sys.argv[1])
