#!/usr/bin/env python3
"""What do the two baseline scripts of 2026-11-10 say for the same days, and what does the journal's poll rule say?

    TX_DIR=<folder that holds tx.py> python3 baseline_check.py 2026-12-14..2026-12-19 2026-12-21..2026-12-26

Run it in the repository. It takes the code of both scripts from the box knowledge/reference and changes two things:
files count from the start of the range, and a job counts only when it started inside the range. The scripts keep
their scope: four profiles, the transcript folder of the main checkout, copies not removed.
"""
import glob
import os
import re
import sys

sys.dont_write_bytecode = True
import wake_flow

BOX = "docs/boxes/knowledge/reference/promoting-the-background-job-"
LOOPS = {"script-1": "for hid, j in open_jobs.items():", "script-2": "for h, j in live.items():"}
CUT = "cut = time.time() - 7 * 86400"
INSIDE = "if not (LO <= __import__('datetime').datetime.fromisoformat(j['ts'].replace('Z', '+00:00')).timestamp() < HI): continue"


def baseline(script, start, end):
    code = re.search(r"```python\n(.*?)```", open(glob.glob(f"{BOX}{script}*.md")[0]).read(), re.S)[1]
    loop = LOOPS[script]
    assert code.count(loop) == 1 and code.count(CUT) == 1, "the box holds another version of the script"
    indent = re.search(r"( *)" + re.escape(loop), code)[1]
    code = code.replace(CUT, "cut = LO").replace(loop, f"{loop}\n{indent}    {INSIDE}")
    code = re.split(r'\nprint\("\\n(?:tool names|early-read samples)', code)[0]  # the rest prints names and commands
    exec(compile(code, script, "exec"), {"LO": start.timestamp(), "HI": end.timestamp(), "__name__": script})


def journal_rule(tx, start, end):
    """Polls as the journal counts them: a foreground run_command with a numeric sleep and a handle."""
    calls = [c for c in tx.tool_calls(start, tx.repository()) if c.name == wake_flow.RUN and not c.agent and start <= c.time < end]
    starts = [c for c in calls if c.input.get("run_in_background") in (True, "true")]
    polls = [c for c in calls if c.input.get("run_in_background") not in (True, "true")
             and re.search(r"\bsleep\s+\d", str(c.input.get("command"))) and "@bg_" in str(c.input.get("command"))]
    print(f"journal's rule on transcripts, main: {len(polls)} polls, {len(starts)} starts, {100 * len(polls) / len(starts):.1f} per 100")


if __name__ == "__main__":
    sys.path.insert(0, os.environ["TX_DIR"])
    import tx
    for text in sys.argv[1:]:
        print(f"\n== {text} Europe/Bucharest")
        for name in LOOPS:
            baseline(name, *wake_flow.days(text))
        journal_rule(tx, *wake_flow.days(text))
