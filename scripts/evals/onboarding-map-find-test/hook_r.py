#!/usr/bin/env python3
"""PostToolUse hook for arm R: show the map once, after the first tool call, then stay silent."""
import json, pathlib, sys

run = pathlib.Path(sys.argv[1])
marker = run / ".r-shown"
if not marker.exists():
    marker.write_text("1")
    print(json.dumps({"hookSpecificOutput": {"hookEventName": "PostToolUse",
                                              "additionalContext": (run / "r-map.txt").read_text()}}))
