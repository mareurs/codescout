#!/usr/bin/env python3
"""Print how long each tool call that names a string took, from a Claude Code session transcript.

usage: probe-tool-call-times.py TRANSCRIPT.jsonl NEEDLE

TRANSCRIPT.jsonl is a session transcript: Claude Code keeps one per session as
`<config dir>/projects/<project>/<session id>.jsonl`.
NEEDLE is a plain substring (no regex, case sensitive).

What it counts: for every `tool_use` block whose input, written out as JSON, contains NEEDLE, the
seconds from that block's transcript timestamp to the timestamp of the `tool_result` block with the
same id. One line per call: tool name, start and end (UTC, as the transcript writes them),
seconds, and the first 100 characters of the input.

Checked once, on 2026-11-18: a call that ran `sleep 50` showed 50.9 s, so the figure carries about
one second of harness overhead on top of the command.

Blind spots:
- The two timestamps are when the harness wrote the transcript lines. The figure therefore includes
  any wait for a permission prompt and any time the call sat in a queue. It is not the tool's own
  run time.
- Not checked: calls sent in parallel in one message. Their results may be written together, so
  their figures may share one end time.
- NEEDLE matches anywhere in the input. A needle that also occurs in an unrelated argument lists
  that call too.
- A call whose result is not in the same file (an interrupted call, a result that arrives after a
  context compaction in another file) prints nothing. A missing line is not a zero.
- Lines that are not valid JSON are skipped without a message.
"""
import json
import sys
from datetime import datetime


def when(stamp):
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def main(argv):
    if len(argv) != 3 or argv[1] in ("-h", "--help"):
        print(__doc__)
        return 0 if len(argv) > 1 and argv[1] in ("-h", "--help") else 2
    path, needle = argv[1], argv[2]
    uses = {}
    with open(path, encoding="utf-8") as transcript:
        for line in transcript:
            try:
                record = json.loads(line)
            except ValueError:
                continue
            stamp = record.get("timestamp")
            content = (record.get("message") or {}).get("content")
            if not stamp or not isinstance(content, list):
                continue
            for block in content:
                if block.get("type") == "tool_use":
                    text = json.dumps(block.get("input"))
                    if needle in text:
                        uses[block["id"]] = (stamp, block["name"], text[:100])
                elif block.get("type") == "tool_result" and block.get("tool_use_id") in uses:
                    started, name, text = uses[block["tool_use_id"]]
                    seconds = (when(stamp) - when(started)).total_seconds()
                    print(f"{name:34s} {started[11:23]} -> {stamp[11:23]}  {seconds:6.1f} s  {text}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
