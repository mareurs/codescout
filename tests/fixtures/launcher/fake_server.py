#!/usr/bin/env python3
"""A small MCP server over stdio for the tests of the launcher (tests/launcher.rs).

A test copies this file, replaces the BEHAVIOUR line and runs the copy as the server.

Behaviours:
  ok                 answers all that the launcher and the tests ask
  exit_at_start      ends with code 3 before it reads anything
  hang               reads and never answers
  no_tools           lists no tool
  busy               says no to codescout/swapReady while the file <log>.busy exists
  slow_yes           answers codescout/swapReady after one second, and other requests meanwhile
  slow_start         answers `initialize` after one second
  die_after_5_calls  ends with code 9 after its fifth answer to a tool call
  no_word            does not know codescout/tookOver
  slow_word          answers codescout/tookOver after half a second, and other requests meanwhile
  late_word          the same after four seconds

Usage: fake_server.py ... --log <file> ...

It appends one JSON line to the log when it starts (its arguments and its session id) and one for
each request that it reads, with the parameters of codescout/tookOver, and one when it answers that
request. The session id that it gives to codescout/swapReady is the text of <log>.session, or
`fake-session` without that file. Its slot is <log>.slots/<pid>.json, with the same session id.
"""

import json
import os
import subprocess
import sys
import threading
import time

BEHAVIOUR = "ok"

LOG = sys.argv[sys.argv.index("--log") + 1]
TOOLS = ["echo", "pid", "sleep", "big", "late", "end_later", "die"]
WRITING = threading.Lock()


def log(record):
    line = json.dumps({"pid": os.getpid(), **record}) + "\n"
    fd = os.open(LOG, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
    os.write(fd, line.encode())
    os.close(fd)


def send(message):
    with WRITING:
        sys.stdout.buffer.write(json.dumps({"jsonrpc": "2.0", **message}).encode() + b"\n")
        sys.stdout.buffer.flush()


def session():
    try:
        with open(LOG + ".session", encoding="utf-8") as file:
            return file.read()
    except FileNotFoundError:
        return "fake-session"


def write_slot():
    os.makedirs(LOG + ".slots", exist_ok=True)
    path = f"{LOG}.slots/{os.getpid()}.json"
    with open(path + ".tmp", "w", encoding="utf-8") as file:
        json.dump({"pid": os.getpid(), "session": session()}, file)
    os.rename(path + ".tmp", path)


def take_word(request):
    log({"told": request})
    send({"id": request, "result": {}})


def later(seconds, action, *args):
    def run():
        time.sleep(seconds)
        action(*args)

    threading.Thread(target=run, daemon=True).start()


def call(name, args, answer):
    """Runs one tool; `answer` sends its text to the client."""
    if name == "echo":
        answer(args["text"])
    elif name == "pid":
        answer(str(os.getpid()))
    elif name == "sleep":
        time.sleep(args["seconds"])
        answer("slept")
    elif name == "big":
        answer("x" * args["bytes"])
    elif name == "late":
        # Answers now and sends a notification after some seconds.
        later(args["seconds"], send, {"method": "notifications/late"})
        answer("later")
    elif name == "end_later":
        later(args["seconds"], os._exit, 0)
        answer("later")
    elif name == "die":
        if "orphan_seconds" in args:
            # A process that outlives this one and keeps its stdout open.
            subprocess.Popen(["sleep", str(args["orphan_seconds"])], stdin=subprocess.DEVNULL)
        if args.get("answer_first"):
            answer("dying")
        if "signal" in args:
            os.kill(os.getpid(), args["signal"])
        os._exit(args.get("code", 1))


def main():
    write_slot()
    log({"start": sys.argv[1:], "session": os.environ.get("CLAUDE_CODE_SESSION_ID")})
    if BEHAVIOUR == "exit_at_start":
        sys.exit(3)
    calls = 0
    for line in sys.stdin.buffer:
        message = json.loads(line)
        if "id" not in message or "method" not in message:
            continue
        request, method = message["id"], message["method"]
        word = method == "codescout/tookOver"
        log({"id": request, "method": method, **({"params": message["params"]} if word else {})})
        if BEHAVIOUR == "hang":
            continue
        if method == "initialize":
            if BEHAVIOUR == "slow_start":
                time.sleep(1)
            info = {"name": "fake", "version": "1"}
            send({"id": request, "result": {"capabilities": {"tools": {}}, "serverInfo": info}})
        elif method == "tools/list":
            names = [] if BEHAVIOUR == "no_tools" else TOOLS
            send({"id": request, "result": {"tools": [{"name": name} for name in names]}})
        elif method == "codescout/swapReady":
            if BEHAVIOUR == "busy" and os.path.exists(LOG + ".busy"):
                send({"id": request, "result": {"ready": False, "why": "a job is running"}})
            else:
                yes = {"id": request, "result": {"ready": True, "session": session()}}
                if BEHAVIOUR == "slow_yes":
                    later(1, send, yes)
                else:
                    send(yes)
        elif word and BEHAVIOUR != "no_word":
            die_flag = LOG + ".die_on_word"
            if os.path.exists(die_flag):
                try:
                    os.unlink(die_flag)
                except FileNotFoundError:
                    pass
                os._exit(9)
            wait = {"slow_word": 0.5, "late_word": 4}.get(BEHAVIOUR)
            if wait:
                later(wait, take_word, request)
            else:
                take_word(request)
        elif method == "tools/call":
            params = message["params"]

            def answer(text, request=request):
                send({"id": request, "result": {"content": [{"type": "text", "text": text}]}})

            call(params["name"], params.get("arguments", {}), answer)
            calls += 1
            if BEHAVIOUR == "die_after_5_calls" and calls == 5:
                os._exit(9)
        else:
            send({"id": request, "error": {"code": -32601, "message": "Method not found"}})


if __name__ == "__main__":
    main()
