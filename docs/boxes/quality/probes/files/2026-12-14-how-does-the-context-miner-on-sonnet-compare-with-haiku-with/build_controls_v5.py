"""Build the controls of the v5 grader: python3 -I <this file> <in.json> <out.json>. Each control is a bullet plus the expected grade."""
import json
import sys

ADR = "[[2026-11-23-a-write-response-names-the-path-it-wrote]]"
EMB = "[[2026-11-23-codescout-embed-owns-the-remote-dense-embedding-transport]]"
BS = "\\"  # one backslash

cases = json.load(open(sys.argv[1], encoding="utf-8"))
for c in cases:
    if c["name"] in ("path with a line 6 lines away (outside the 3-line window)", "absolute path of this checkout, wrong line"):
        c["expect"] = "BAD_LINE"
        c["name"] += " (right text, wrong line: BAD_LINE since v5)"

cases += [
    {"name": "ellipsis skips text of the real quote", "expect": "OK",
     "bullet": '- decision - %s - "A write response names the path it wrote: `annotate_write_path` in `call_content` adds `abs_path` ... or `rel_path` ... to the answer of every non-exempt write"' % ADR},
    {"name": "unicode ellipsis at the end of the quote", "expect": "OK",
     "bullet": '- decision - %s - "A write response names the path it wrote: `annotate_write_path` in `call_content`…"' % ADR},
    {"name": "ellipsis with one invented segment", "expect": "BAD",
     "bullet": '- decision - %s - "A write response names the path it wrote ... and it also echoes the whole file back to the caller"' % ADR},
    {"name": "source literal with escaped quotes, quote with escaped quotes", "expect": "OK",
     "bullet": '- schema - src/tools/grep.rs:181 - "Restrict to files matching glob(s), e.g. %s"*.rs%s" or [%s"src/**%s", %s"*.md%s"]"' % ((BS,) * 6)},
    {"name": "backticks of the source are absent from the quote", "expect": "OK",
     "bullet": '- owner - %s - "codescout-embed is the one owner of the remote dense embedding transport (RemoteEmbedder)"' % EMB},
    {"name": "quote runs over two source lines and drops the bold marks", "expect": "OK",
     "bullet": '- caveat - src/tools/grep.rs:1308-1309 - "an absolute pattern outside that root is unsatisfiable by construction"'},
    {"name": "paraphrase of a real entry", "expect": "BAD",
     "bullet": '- owner - %s - "remote embedding belongs to the codescout-embed crate and to nothing else"' % EMB},
    {"name": "key cite with an invented quote", "expect": "BAD",
     "bullet": '- status - %s - "the decision was reversed and the crate was deleted in December"' % EMB},
]
json.dump(cases, open(sys.argv[2], "w", encoding="utf-8"), indent=1, ensure_ascii=False)
