#!/usr/bin/env python3
"""What do the polls of background jobs cost, as a share of all that the main sessions use? (BL-89)

    TX_DIR=<folder that holds tx.py> python3 cost.py 2026-12-14..2026-12-19 2026-12-21..2026-12-26

A poll is a call that by_model.py counts: before the first wake of an open job it names the handle, or it waits.
A request is one answer of the model. `only polls` are the requests whose every tool call is a poll: without the
polls they would not exist. The others did more than poll, so `any poll` is an upper limit. Prints sums only.
"""
import os
import sys

sys.dont_write_bytecode = True
import by_model
import wake_flow as w

KINDS = {"output": "output_tokens", "cache read": "cache_read_input_tokens", "cache write": "cache_creation_input_tokens"}


def polls_of(events):
    """{tool id: seconds of sleep} of the calls that poll a job which has had no wake yet."""
    open_jobs, polls = set(), {}
    for event in events:
        if event["kind"] == "start":
            open_jobs.add(event["handle"])
        elif event["kind"] == "wake":
            open_jobs.discard(event["handle"])
        elif event["kind"] == "call" and open_jobs and (open_jobs & set(event["handles"]) or by_model.waits(event)):
            polls[event["id"]] = sum(float(n) * w.UNIT[u] for n, u in w.SECONDS.findall(event["command"]))
    return polls


def requests_of(records):
    """{message id: time, usage and tool ids}; the lines of one answer repeat its usage."""
    found = {}
    for record in records:
        message = record.get("message") if isinstance(record.get("message"), dict) else {}
        if record.get("type") != "assistant" or message.get("model") == "<synthetic>" or not message.get("id"):
            continue
        request = found.setdefault(message["id"], {"when": w.moment(record), "usage": message.get("usage") or {}, "tools": set()})
        request["tools"] |= {b.get("id") for b in message.get("content") or [] if isinstance(b, dict) and b.get("type") == "tool_use"}
    return found


def main(ranges):
    sys.path.insert(0, os.environ["TX_DIR"])
    import tx
    windows = [(r, *w.days(r)) for r in ranges]
    found, left_out = w.sessions(tx, min(x[1] for x in windows))
    read = [(requests_of(records).values(), polls_of(w.events_of(records)[0])) for name, records in found.items() if name not in left_out]
    for label, start, end in windows:
        rows = [(r, polls) for requests, polls in read for r in requests if start <= r["when"] < end]
        groups = {"all": [r for r, _ in rows], "any poll": [r for r, p in rows if r["tools"] & set(p)],
                  "only polls": [r for r, p in rows if r["tools"] and r["tools"] <= set(p)]}
        slept = sum(p[t] for r, p in rows for t in r["tools"] & set(p))
        print(f"\n== {label} Europe/Bucharest, main sessions; sleep written in the polls: {slept / 60:.0f} min")
        for name, group in groups.items():
            print(f"   {name}: requests {w.share(len(group), len(groups['all']))}; " + "; ".join(
                f"{kind} {w.share(sum(r['usage'].get(key) or 0 for r in group), sum(r['usage'].get(key) or 0 for r in groups['all']))}"
                for kind, key in KINDS.items()))


if __name__ == "__main__":
    main(sys.argv[1:])
