"""Check the quotes of this collection against a capture of what Claude Code sent, and snapshot its tools.

    codescout box context-engineering/claude-patterns snapshot <capture> [--min-index N]

<capture> is a folder of `req-*.json` request bodies, as `capture_tool_schemas.py serve` of llm-proxy
writes them, or one such file. `--min-index N` skips the requests numbered below N, to isolate one run.

For each live entry, every fragment of its `**Quote:**` line (the text inside "...", split at " … ") is
searched in the `tools[]`, system and message text of the requests, with whitespace collapsed:
    holds     every fragment occurs
    changed   a fragment is missing and every tool that the entry's `source` names is in the capture
    not seen  a fragment is missing and a tool of its `source` is absent (or the source names a guide or
              server instructions, which no `tools[]` holds): this capture cannot judge it
    no quote  the entry has no quoted fragment

The run saves `<CODESCOUT_BOX_STATE>/snapshots/<UTC time>.json`: each tool's name, the sha256 of its
description and schema, and its size, with no text, since a capture holds the client's private context.
It compares that with the previous snapshot and names the tools that changed, appeared or left.

Read-only on the box: it edits no entry. A refusal prints `NOT DONE — <reason>` and exits 2.
"""
import argparse
import datetime
import glob
import hashlib
import json
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
QUOTE_LINE = re.compile(r"^\*\*Quote:\*\*[ \t]*(.+)$", re.MULTILINE)
SOURCE_LINE = re.compile(r"^source:[ \t]*(.+)$", re.MULTILINE)
QUOTED = re.compile(r'"((?:[^"\\]|\\.)*)"')
MIN_FRAGMENT = 12


def squash(text):
    return re.sub(r"\s+", " ", str(text)).strip()


def fragments(quote_line):
    """The searchable pieces of one `**Quote:**` line."""
    out = []
    for raw in QUOTED.findall(quote_line):
        text = raw.replace('\\"', '"').replace("\\\\", "\\")
        for piece in re.split(r"\s*…\s*", text):
            piece = squash(piece).strip(" .,;:")
            if len(piece) >= MIN_FRAGMENT:
                out.append(piece)
    return out


def flatten(value):
    """All string leaves of a JSON value, joined."""
    if isinstance(value, str):
        return value
    if isinstance(value, list):
        return " ".join(flatten(v) for v in value)
    if isinstance(value, dict):
        return " ".join(flatten(v) for v in value.values())
    return ""


def read_requests(capture, min_index):
    if os.path.isfile(capture):
        files = [(1, capture)]
    else:
        files = []
        for f in glob.glob(os.path.join(capture, "req-*.json")):
            m = re.search(r"req-(\d+)\.json$", f)
            if m and int(m.group(1)) >= min_index:
                files.append((int(m.group(1)), f))
        files.sort()
    requests = []
    for _, f in files:
        with open(f, encoding="utf-8") as fh:
            requests.append(json.load(fh))
    return requests


def tool_digest(tool):
    text = tool.get("description", "") + json.dumps(tool.get("input_schema", {}), sort_keys=True)
    return {"sha256": hashlib.sha256(text.encode("utf-8")).hexdigest(), "chars": len(text) + len(tool.get("name", ""))}


def source_tools(source, tool_names):
    """Split the entry's `source` into the tools it names, present in the capture or absent from it.

    `source` reads `<server>/<tool>, <tool>; <server>/<tool>`: groups split at `;`, a server before `/`,
    tools split at `,`. A name that is not one identifier (`pages guide`, `deferred tools`) is a surface
    that no `tools[]` holds, so it always counts as absent.
    """
    present, absent = [], []
    for group in source.split(";"):
        names = group.split("/", 1)[-1]
        for name in (n.strip() for n in names.split(",")):
            if not name:
                continue
            found = re.fullmatch(r"[A-Za-z_][A-Za-z0-9_-]*", name) and any(
                t == name or t.endswith("__" + name) for t in tool_names)
            (present if found else absent).append(name)
    return present, absent


def previous_snapshot(folder):
    files = sorted(glob.glob(os.path.join(folder, "*.json")))
    if not files:
        return None, None
    with open(files[-1], encoding="utf-8") as fh:
        return os.path.basename(files[-1])[:-5], json.load(fh).get("tools", {})


def diff_line(prev_name, prev, tools):
    if prev is None:
        return "tools: first snapshot: nothing to compare"
    changed = sorted(n for n in tools if n in prev and prev[n]["sha256"] != tools[n]["sha256"])
    added = sorted(n for n in tools if n not in prev)
    removed = sorted(n for n in prev if n not in tools)

    def part(word, names):
        return f"{word} {len(names)}" + (f" ({', '.join(names)})" if names else "")

    return f"tools since {prev_name}: {part('changed', changed)}; {part('added', added)}; {part('removed', removed)}"


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    parser = argparse.ArgumentParser(prog="snapshot", add_help=False)
    parser.add_argument("capture", nargs="?")
    parser.add_argument("--min-index", type=int, default=1)
    try:
        opts, extra = parser.parse_known_args(args)
    except SystemExit:
        print(f"{REFUSAL}cannot read the arguments; usage: codescout box <key> snapshot <capture> [--min-index N]")
        return 2
    if extra or not opts.capture:
        print(f"{REFUSAL}give one capture folder or request file; usage: codescout box <key> snapshot <capture> [--min-index N]")
        return 2
    state = os.environ.get("CODESCOUT_BOX_STATE")
    if not state:
        print(f"{REFUSAL}CODESCOUT_BOX_STATE is not set; run it as `codescout box <key> snapshot <capture>`")
        return 2
    if not os.path.exists(opts.capture):
        print(f"{REFUSAL}{opts.capture} does not exist")
        return 2
    try:
        requests = read_requests(opts.capture, opts.min_index)
    except (OSError, ValueError) as e:
        print(f"{REFUSAL}cannot read the capture: {e}")
        return 2
    if not requests:
        print(f"{REFUSAL}no req-*.json at index >= {opts.min_index} in {opts.capture}")
        return 2

    tools = {}
    corpus_parts = []
    for req in requests:
        for tool in req.get("tools") or []:
            tools[tool.get("name", "")] = tool_digest(tool)
            corpus_parts.append(tool.get("description", ""))
            corpus_parts.append(flatten(tool.get("input_schema", {})))
        corpus_parts.append(flatten(req.get("system", "")))
        corpus_parts.append(flatten(req.get("messages", [])))
    corpus = squash(" ".join(corpus_parts))

    box = codescout.box.key()
    root = os.environ.get("CODESCOUT_PROJECT", ".")
    where = ["--project", root] if os.environ.get("CODESCOUT_PROJECT") else []
    try:
        answer = codescout.run("box", *where, box, "list", "--json")
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        print(f"{REFUSAL}`codescout box {box} list --json` returned no `entries` list")
        return 2

    counts = {"holds": 0, "changed": 0, "not seen": 0}
    lines = []
    for entry in sorted(entries, key=lambda e: str(e.get("key", ""))):
        try:
            with open(os.path.join(root, entry["path"]), encoding="utf-8") as fh:
                body = fh.read()
        except OSError as e:
            print(f"{REFUSAL}cannot read {entry.get('path')}: {e}")
            return 2
        quote = QUOTE_LINE.search(body)
        pieces = fragments(quote.group(1)) if quote else []
        if not pieces:
            lines.append(f"- no quote [[{entry['key']}]]")
            continue
        missing = [p for p in pieces if p not in corpus]
        if not missing:
            counts["holds"] += 1
            continue
        source = SOURCE_LINE.search(body)
        source = source.group(1).strip() if source else ""
        present, absent = source_tools(source, tools)
        if present and not absent:
            counts["changed"] += 1
            lines.append(f'- changed [[{entry["key"]}]]: not found: "{missing[0]}"'
                         + (f" (+{len(missing) - 1} more)" if len(missing) > 1 else ""))
        elif present:
            counts["not seen"] += 1
            lines.append(f"- not seen [[{entry['key']}]]: its source is partly in the capture "
                         f"(present: {', '.join(present)}; absent: {', '.join(absent)})")
        else:
            counts["not seen"] += 1
            lines.append(f"- not seen [[{entry['key']}]]: no tool of its source ({source}) is in the capture")

    folder = os.path.join(state, "snapshots")
    os.makedirs(folder, exist_ok=True)
    prev_name, prev = previous_snapshot(folder)
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    path = os.path.join(folder, f"{stamp}.json")
    with open(path, "w", encoding="utf-8") as fh:
        json.dump({"taken": stamp, "capture": os.path.abspath(opts.capture), "requests": len(requests),
                   "tools": tools}, fh, indent=1, sort_keys=True)

    n = len(requests)
    print(f"snapshot: {len(tools)} tools from {n} request{'s' if n != 1 else ''} of {opts.capture}; saved {path}")
    print(diff_line(prev_name, prev, tools))
    print(f"quotes: {counts['holds']} hold, {counts['changed']} changed, {counts['not seen']} not seen")
    print(f"Scope: tools[], system and messages of {n} request{'s' if n != 1 else ''}; a guide or a server "
          "instruction counts only where a request holds it, so its quotes read as not seen or changed otherwise.")
    if lines:
        print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
