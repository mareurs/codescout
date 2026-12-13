"""Check the quotes of this collection against a capture of what Claude Code sent, and snapshot its tools.

    codescout box context-engineering/claude-patterns snapshot <capture> [--min-index N] [--since <older capture>]

<capture> is a folder of `req-*.json` request bodies, as `capture_tool_schemas.py serve` of llm-proxy
writes them, or one such file. `--min-index N` skips the requests numbered below N, to isolate one run.

For each live entry, every fragment of its `**Quote:**` line (the text inside "...", split at " … ") is
searched in the `tools[]`, system and message text of the requests, with whitespace collapsed and
backticks dropped on both sides:
    holds     every fragment occurs
    changed   a fragment is missing and every tool that the entry's `source` names is in the capture
    not seen  a fragment is missing and a tool of its `source` is absent (or the source names a guide or
              server instructions, which no `tools[]` holds): this capture cannot judge it
    no quote  the entry has no quoted fragment

A capture is the snapshot: keep each one outside the repository, since it holds the client's private
context. `--since <older capture>` compares the tools of the two (the sha256 of each description and
schema) and names the tools that changed, appeared or left.

A tool's text depends on how the client ran, not only on its version: headless `claude -p` and the
interactive client send different `Bash` texts, and two headless runs with different prompts and
`--allowedTools` did too. So re-read a `changed` entry in the mode its quote came from, and compare
with `--since` only captures made by the same command. A deferred tool enters `tools[]` only after a
`ToolSearch` call loads it, so a capture run should load the tools that the entries cite.

Read-only: it edits no entry and writes no file. A refusal prints `NOT DONE — <reason>` and exits 2.
"""
import argparse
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
    """Collapse whitespace and drop backticks: markdown code marks are formatting, not text."""
    return re.sub(r"\s+", " ", str(text).replace("`", "")).strip()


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


def tool_digests(requests):
    """{name: digest} of every tool in the requests; a later request wins."""
    return {tool.get("name", ""): tool_digest(tool) for req in requests for tool in req.get("tools") or []}


def diff_line(prev_name, prev, tools):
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
    parser.add_argument("--since")
    usage = "usage: codescout box <key> snapshot <capture> [--min-index N] [--since <older capture>]"
    try:
        opts, extra = parser.parse_known_args(args)
    except SystemExit:
        print(f"{REFUSAL}cannot read the arguments; {usage}")
        return 2
    if extra or not opts.capture:
        print(f"{REFUSAL}give one capture folder or request file; {usage}")
        return 2
    for path in (opts.capture, opts.since):
        if path is not None and not os.path.exists(path):
            print(f"{REFUSAL}{path} does not exist")
            return 2
    try:
        requests = read_requests(opts.capture, opts.min_index)
        older = read_requests(opts.since, 1) if opts.since else None
    except (OSError, ValueError) as e:
        print(f"{REFUSAL}cannot read the capture: {e}")
        return 2
    for path, reqs, index in ((opts.capture, requests, opts.min_index), (opts.since, older, 1)):
        if reqs is not None and not reqs:
            print(f"{REFUSAL}no req-*.json at index >= {index} in {path}")
            return 2

    tools = tool_digests(requests)
    corpus_parts = []
    for req in requests:
        for tool in req.get("tools") or []:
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

    n = len(requests)
    print(f"snapshot: {len(tools)} tools from {n} request{'s' if n != 1 else ''} of {opts.capture}")
    if older is not None:
        print(diff_line(opts.since, tool_digests(older), tools))
    print(f"quotes: {counts['holds']} hold, {counts['changed']} changed, {counts['not seen']} not seen")
    print(f"Scope: tools[], system and messages of {n} request{'s' if n != 1 else ''}; a guide or a server "
          "instruction counts only where a request holds it, so its quotes read as not seen or changed otherwise.")
    if lines:
        print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
