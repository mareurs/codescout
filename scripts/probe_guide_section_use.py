#!/usr/bin/env python3
"""Which SECTIONS of an auto-injected guide topic does a session go on to engage?

Motivating question (docs/boxes/quality/bugs/2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63.md):
`tracker-conventions` was ~39 KB delivered whole; splitting it was gated on knowing which of
its sections real sessions actually engage. This probe measures that, and still does for
`librarian`. (`tracker-conventions` is now one guide of under 1 KB with no sections to score.)

WHAT EACH PREDICATE LITERALLY COUNTS
------------------------------------
injection
    One occurrence of an OPENING auto-injection marker, in either emitted form:
        <!-- auto-injected get_guide('TOPIC') — first call this session ... -->   (whole topic)
        <!-- auto-injected get_guide('TOPIC') § <heading> — first call this session ... -->   (one section)
    inside a `tool_result` block on a `type:"user"` line. Per the 2026-08-27 parsing
    contract (docs/evals/data/2026-08-27-guide-injection/rubric-BRIEF.md § 2), which
    documents three traps this honours:
      * every injection carries BOTH an opening and a closing marker -> count openings only;
      * `{topic}` / `{}` are the literal Rust format string from src/tools/core/types.rs
        and appear in transcripts that merely READ that source -> only real topic names;
      * a marker in assistant `text` or a user's typed message is a DISCUSSION mention,
        not a delivery -> only markers inside a tool_result count.

    Each opening is one injection, so a session that was served a whole-topic block and section
    blocks of the same topic counts every delivery. The preamble line (`... preamble — no section
    declares ...`) is a third emitted form and is NOT counted: it delivers no section.

section-attributable activity
    A `tool_use` block on an `assistant` line, at a LATER line index in the same
    transcript than the injection, whose tool name is a MECHANISM TOOL (artifact* /
    librarian*) and whose serialized input matches one of the SECTION_SIGNATURES below.

    The mechanism-tool restriction is load-bearing, not tidiness. Matching signature
    strings against ANY tool input makes the probe fire on sessions that merely WRITE
    ABOUT these mechanisms -- docs, guides, this script. Measured 2026-08-31 on the
    positive control: the single `create_file` call that wrote this file has an input
    containing `link_scan`, `entry_prefix`, `expects_augmentation`, `render_template`,
    `params_schema`, `**Valid:**`, `patch-id` and `docs/issues/archive/`, and scored the
    session as engaging ALL SIX sections at 100%. In a repo whose sessions routinely
    write about the librarian, that channel is the common case, not an edge case.

    *** THIS MEASURES RELEVANCE, NOT CAUSATION. ***
    It cannot distinguish "did this because the guide said so" from "would have done it
    anyway". The asymmetry is what makes it usable, and it only points one way:

      - a section with ZERO post-injection activity is STRONG evidence of waste. The
        session never engaged that subject matter at all, so those bytes cannot have
        been used, whatever the agent was thinking.
      - a section WITH activity is WEAK evidence of use. It is an upper bound; the
        activity may be entirely guide-independent.

    So: trust the zeros, discount the non-zeros. Any conclusion this probe supports must
    run in the zero direction.

WHAT IT CANNOT SEE
------------------
* Prose citation (the 08-27 study's `U3_CITED`) and echo (`U1_ECHO`). Those need a reader.
  This is deliberately the behavioural arm only -- which is the arm that study called
  decision-relevant, because it is the one unaffected by redacted thinking text.
* Reasoning. Thinking text became visible in transcripts on 2026-08-27
  (llm-proxy:6f3cb62); this probe does not read it. A session that read a section and
  correctly decided to do nothing is scored identically to one that never read it.
* Anything in a session whose transcript has been deleted. See --frame-attrition:
  76 of the 106 sessions in the frozen 2026-08-27 frame were already gone by 2026-08-31,
  and the attrition is severely structured (5% survival in .claude vs 71% in .claude-sdd).
  Do NOT treat a disk scan as a re-read of that frame.

USAGE
-----
    python3 scripts/probe_guide_section_use.py                    # default topic, all profiles
    python3 scripts/probe_guide_section_use.py --topic librarian
    python3 scripts/probe_guide_section_use.py --since 2026-08-27
    python3 scripts/probe_guide_section_use.py --frame-attrition  # why the old frame is unusable
    python3 scripts/probe_guide_section_use.py --session <uuid>   # positive control on one session
    python3 scripts/probe_guide_section_use.py --json
"""

from __future__ import annotations

import argparse
import collections
import json
import os
import re
import sys
from pathlib import Path

# --- topics ------------------------------------------------------------------------
# The ten real topic names. Trap 2 above: accept only these, never a bare `{topic}`.
TOPICS = [
    "error-handling",
    "iron-laws-detail",
    "librarian",
    "librarian-runtime",
    "progressive-disclosure",
    "project-activation-bootstrap",
    "symbol-navigation",
    "tracker-conventions",
    "untrusted-content",
    "workspace-state",
]

PROFILES = [".claude", ".claude-sdd", ".claude-kat"]

# Only calls that OPERATE the librarian mechanism count as activity. A call that merely
# mentions it in a payload (writing a guide, a doc, this script) does not -- see the
# module docstring's measured self-trigger. Substring match, so it covers the MCP-prefixed
# forms (`mcp__codescout__doc`, `mcp__codescout__artifact`, `artifact_augment`, ...).
#
# BOTH names are listed and the union is REQUIRED, not tidiness. The 2026-09-02 tool
# collapse renamed `artifact` / `artifact_event` / `artifact_augment` / `artifact_refresh`
# to `doc` (`6e8b4170`, `dac1068a`), but the corpus this probe reads is HISTORICAL: a
# transcript written before the collapse carries `artifact`, one written after carries
# `doc`, and a session keeps its old binary until `cargo rb` + `/mcp`. Drop either name
# and the probe goes blind in one direction while its output stays well-formed and
# differentiated -- the worst shape, because nothing signals the change. Measured
# 2026-09-03: 9 of 1,382 relevant transcripts already carried the new name, and every
# future session moves that ratio the same way, so a run today is nearly correct and the
# same command in a month is materially wrong.
# docs/issues/archive/2026-09-03-probe-mechanism-filter-omits-the-renamed-doc-tool.md
#
# `"doc"` is slightly greedy under a substring test: it would also match a hypothetical
# `mcp__codescout__docs_*`. No such tool exists in the registry today, and this is no
# longer just a comment saying so: `mechanism_tools_registry_problems()` below checks it
# against a LIVE registry snapshot whenever main() can reach one. If a colliding tool is
# ever added, tighten `is_mechanism_tool` to match the full `mcp__codescout__<name>` form
# rather than widening this tuple further -- widening is what made this defect possible,
# and the check below will say so instead of staying silent the way it did the first time.
# docs/issues/archive/2026-09-24-residual-mechanism-tools-from-served-registry.md
MECHANISM_TOOLS = (
    "doc",
    "librarian",
    "artifact",   # legacy -> doc: pre-ceb5b57a name; usage.db is historical so both must match
)

# Which of the names above this file currently expects to be LIVE (i.e. not retired) in the
# served registry. "artifact" is deliberately excluded -- a retired name by definition does
# not answer a live registry, and existence-checking a name already known to be gone would
# just be a second, noisier way of saying what the `legacy ->` comment above already says.
#
# Deliberately NOT named `*_TOOLS`: that would open a SECOND block under
# `provenance_probes_reference_only_real_tool_names`'s bare-name scan
# (`^[A-Z][A-Z_0-9]*_TOOLS\s*=`, src/server.rs), and "artifact"'s absence from it would then
# need its own `legacy ->` marker there too, to avoid a false failure. Simplest is to not
# create the block: this tuple is read only by the Python functions below, at RUN TIME --
# which is also why it can't just reuse the `# legacy -> doc:` comment on the line above.
# That text is a Python comment, invisible to anything but the Rust regex that reads the
# SOURCE FILE. The two checks answer related but different questions: Rust asks "does every
# non-legacy name in every scripts/*_TOOLS block exist, statically, in the source"; Python
# asks "is THIS probe's specific doc/librarian assumption still true, right now, against a
# live binary" -- neither can stand in for the other.
_MECHANISM_TOOLS_EXPECTED_LIVE = ("doc", "librarian")

GUIDE_DIR = Path(__file__).resolve().parent.parent / "src" / "prompts" / "guides"
# The text of a segment that is moved into the box lives at `<this>/<entry key>/<segment>.md`; the
# guide on disk holds only a `<!-- @box -->` line in its place (`src/markdown/prompt_assembly.rs`).
BOX_TEXT_DIR = (
    Path(__file__).resolve().parent.parent
    / "docs/boxes/context-engineering/composition/files"
)
BOX_LINE = "<!-- @box -->"
FROZEN_FRAME = (
    Path(__file__).resolve().parent.parent
    / "docs/evals/data/2026-08-27-guide-injection/corpus-frame.json"
)


"""Input keys whose values are free prose an agent WROTE, not parameters it SET.

Stripping these is what separates operating the mechanism from writing about it. A bug
file whose body discusses `expects_augmentation` is not a session declaring one -- but
its `artifact(action="create")` call carries that word in `body`, and scored 26 hits on
`Declaring an augmentation` in the 2026-08-31 positive control before this existed.

This matters more than the symmetric error: a false positive turns a true zero into a
non-zero, and the zeros are the only direction this probe is licensed to conclude in.
"""
PROSE_KEYS = {
    "body",
    "content",
    "text",
    "title",
    "summary",
    "prompt",
    "message",
    "description",
    "new_string",
    "old_string",
    "semantic",
    "query",
    "notes",
}

# A string value longer than this is prose an agent composed, not a parameter it set.
MAX_PARAM_CHARS = 200

# Values here are topical labels about the subject, never parameters operating on it.
LABEL_KEYS = {"tags", "owners"}

# Author-supplied metadata: the KEYS are structural signal (`entry_high_water_GF`),
# the VALUES are prose. Keep the former, drop the latter.
KEYS_ONLY_CONTAINERS = {"extra"}


def strip_prose(obj):
    """Blank out prose VALUES while keeping every key NAME and every short parameter.

    Three rules, each closing a leak found by the 2026-08-31 positive control:

    * a value under a PROSE_KEYS key is blanked -- but the key survives, because
      `patch={"extra": {"unverified": "..."}}` carries its signal in the key and IS
      mechanism operation;
    * `tags` and `owners` values are blanked. Tags are topical labels DESCRIBING the
      subject -- a bug filed about `append_entry` carries it as a tag, which is the
      purest form of describe-not-operate. `extra` keeps its keys and blanks its
      values, so `extra: {"entry_high_water_GF": 8}` still counts (a real allocator
      write) while `extra: {"unverified": "...append_entry..."}` no longer does;
    * any string value longer than MAX_PARAM_CHARS is blanked, whatever its key. Short
      strings are parameters (`"create"`, `"bug"`, `"docs/issues/x.md"`); long ones are
      prose an agent composed. This is the general form of the rule, and it catches the
      leak a fixed key list cannot -- a signature word buried in an unanticipated
      long-text field.
    """
    if isinstance(obj, dict):
        out = {}
        for k, v in obj.items():
            if k in PROSE_KEYS:
                out[k] = ""
            elif k in LABEL_KEYS:
                # Keep the key and the shape; discard what the labels SAY.
                out[k] = [""] * len(v) if isinstance(v, list) else ""
            elif k in KEYS_ONLY_CONTAINERS and isinstance(v, dict):
                out[k] = {ik: "" for ik in v}
            else:
                out[k] = strip_prose(v)
        return out
    if isinstance(obj, list):
        return [strip_prose(v) for v in obj]
    if isinstance(obj, str) and len(obj) > MAX_PARAM_CHARS:
        return ""
    return obj



def is_mechanism_tool(name: str) -> bool:
    """True for calls that OPERATE the librarian, false for calls that merely mention it."""
    return any(t in name for t in MECHANISM_TOOLS)


def live_tool_names(binary: str | None = None) -> set[str] | None:
    """Live MCP tool names via a real `tools/list` handshake, or None if unreachable.

    Reuses `probe_tool_surface.py`'s `fetch_tools` -- the transport that already performs
    this exact handshake -- imported the same way `tests/test_probe_augmentation_restore.py`
    imports its own subject, rather than hand-rolling a second `initialize` / `tools/list`
    exchange that could drift from the first one independently.

    Returns None, and NEVER raises, when there is no way to ask right now: no binary on
    disk, or any failure during the handshake (crashed process, malformed reply, a binary
    that exists but does not speak this protocol). This script's actual job (module
    docstring) is offline analysis of already-recorded transcripts, which must keep working
    on a machine with no fresh `target/debug/codescout` -- the same reasoning `docs/
    PROBES.md` gives for `probe_tool_surface.py`'s own binary-optional design. A caller that
    needs "no binary" apart from "checked, found nothing wrong" gets that from the None.
    """
    binary = binary or str(Path(__file__).resolve().parent.parent / "target/debug/codescout")
    if not Path(binary).exists():
        return None
    import importlib.util

    spec = importlib.util.spec_from_file_location(
        "probe_tool_surface", Path(__file__).resolve().parent / "probe_tool_surface.py"
    )
    module = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
        tools = module.fetch_tools(binary)
    except Exception:
        return None
    return {t["name"] for t in tools}


def mechanism_tools_registry_problems(live: set[str]) -> list[str]:
    """Check MECHANISM_TOOLS against one live registry snapshot (`live`, a set of names).

    Pure function taking `live` as data -- it never spawns a process itself -- specifically
    so a test can hand it a FABRICATED registry (a rename, an extra colliding tool) without
    needing a real build on disk, and so a red produced against a fake registry is
    reproducible without racing the shared `target/` this checkout's other sessions build in.

    Two INDEPENDENT checks. A registry can fail either, both, or neither -- report every
    problem found, never just the first hit:

    1. EXISTENCE. Every name `_MECHANISM_TOOLS_EXPECTED_LIVE` calls live must actually be a
       registered tool. This is the parent bug's failure mode, replayed as a standing check
       instead of a manual before/after comparison: the `artifact` -> `doc` rename would
       have failed this the day it happened instead of going unnoticed for days.
       docs/issues/archive/2026-09-03-probe-mechanism-filter-omits-the-renamed-doc-tool.md
    2. BOUNDEDNESS. No live tool OUTSIDE `MECHANISM_TOOLS` may satisfy the substring test
       `is_mechanism_tool` actually runs. The "`doc` is slightly greedy" comment above
       `MECHANISM_TOOLS` named this as a risk that was true but unenforced; this enforces it.

    What this does NOT do, and cannot: decide which tool names conceptually belong in
    MECHANISM_TOOLS. `Tool` (src/tools/core/types.rs) carries no category/kind field
    distinguishing "operates the librarian mechanism" from any other tool, so that
    membership judgement has no registry surface to derive from -- the same documented
    ceiling `write_capable` already carries in `provenance_probes_reference_only_real_tool_
    names` (src/server.rs): "kept explicit because the registry cannot answer it." What CAN
    be checked, and is checked here, is whether the hand-made judgement still agrees with a
    live registry -- existence and boundedness, never membership itself.
    """
    problems = []
    for name in _MECHANISM_TOOLS_EXPECTED_LIVE:
        if name not in live:
            problems.append(
                f"MECHANISM_TOOLS expects {name!r} to be a live tool, but the served "
                f"registry has no tool by that name -- likely a rename this file was not "
                f"updated for, exactly like the 2026-09-02 artifact -> doc collapse"
            )
    unexpected = sorted(t for t in live if t not in MECHANISM_TOOLS and is_mechanism_tool(t))
    if unexpected:
        problems.append(
            "is_mechanism_tool's substring test also matches live tool(s) "
            f"{unexpected!r}, which MECHANISM_TOOLS never intended to name -- the "
            "\"doc is slightly greedy\" comment above MECHANISM_TOOLS said this COULD "
            "happen; it has, and every session this ships a section-use report for would "
            "silently count that tool's calls as librarian activity until the tuple is "
            "narrowed"
        )
    return problems




def opening_prefix(topic: str) -> str:
    """The part of an OPENING marker that both emitted forms share (fast-reject needle).

    `src/tools/core/guide_emit.rs` writes two opening lines for a delivered guide:
      * whole topic (`guide_block`, :113):
            `auto-injected get_guide('T') — first call this session ...`
      * one section (`guide_blocks_for`, :283):
            `auto-injected get_guide('T') § <heading> — first call this session ...`
    """
    return f"auto-injected get_guide('{topic}')"


def opening_pattern(topic: str) -> "re.Pattern[str]":
    """Match the OPENING form of BOTH injection shapes, and neither closing form (trap 1).

    docs/issues/archive/2026-10-06-the-guide-use-probe-opening-marker-cannot-see-section-grain-injections.md:
    the probe once searched only for the whole-topic wording, so a topic that declares sections
    (`librarian`) read as having no injections after section-grain serving began.

    Three properties are load-bearing:
      * ` — first call` is REQUIRED. The closing forms (`<!-- end auto-injected get_guide('T') -->`
        and `... § <heading> -->`) never carry it, and neither does the preamble line
        (`... preamble — no section declares ...`), which is deliberately not an injection here.
      * the optional heading part may not cross `-->` or `<!--`. `scan_transcript` joins a
        list-shaped tool_result with a space, so a section CLOSING marker can share a line with the
        next block's opening; without this bound the match would run from the closing marker into
        a different topic's opening and count it for this one.
      * a heading may itself contain ` — ` (e.g. `docs/trackers/ — Backing Store ...`), so the heading
        part is lazy and stops at the first ` — first call` it can reach, never at an earlier dash.
    """
    heading = r"(?: § (?:(?!-->|<!--)[^\n])*?)?"
    return re.compile(re.escape(opening_prefix(topic)) + heading + " — first call")





# --- section signatures ------------------------------------------------------------
# Each rule: (section-name, tool-name or None for any, [substrings that must ALL appear
# in the serialized tool input]). Deliberately NARROW -- a rule that fires on ordinary
# activity would manufacture use where there is none, and this probe's whole value is in
# its zeros. Each entry names what it misses.
SECTION_SIGNATURES: dict[str, dict[str, list[tuple[str | None, list[str]]]]] = {
    # `librarian` rules, keyed at the `##` grain `current_section_bytes` splits on (a `###` child
    # such as § doctor — the report's scope folds into its parent's bytes and its parent's rules). Each rule
    # is read off the section's own text and its `serves:` declaration, and each is the
    # structural call a reader of that section would make -- never a word in a payload.
    #
    # HONEST LIMIT, stated once for the whole topic: a `librarian` section is DELIVERED when a
    # call of the shape it `serves:` arrives, so a LATER call of that same shape scores it
    # engaged for the rest of the session. That is "the session kept doing this", an upper
    # bound by this probe's own contract -- the zeros are the evidence, not the non-zeros.
    "librarian": {
        # create's required fields; get by id. MISSES: the identifier advice (`id` vs `rel_path`),
        # which has no structural trace.
        "Artifact Model": [
            (None, ['"action": "create"', '"rel_path"']),
            (None, ['"action": "get"', '"id"']),
        ],
        # Entering through the catalog instead of `read_file`. MISSES the thing it forbids
        # (`read_file` on docs/trackers/, a non-mechanism tool), so a zero here is not compliance.
        "docs/trackers/ — Backing Store, Not a Docs Folder": [
            (None, ['"action": "get"', '"heading"']),
            (None, ['"action": "find"', '"semantic"']),
        ],
        # The filter AST and the shortcut params. MISSES a `find` with no filter at all.
        "Filter Syntax": [
            (None, ['"action": "find"', '"filter"']),
            (None, ['"action": "find"', '"scope"']),
            (None, ['"action": "find"', '"kind"']),
            (None, ['"action": "find"', '"status"']),
            (None, ['"entry_filter"']),
        ],
        # § Reach for augmentation (a `###` child): rows go in through append_entry, not a table.
        # The `##` parent is an orientation paragraph pointing at tracker-conventions.
        "Tracker Workflow": [
            (None, ['"action": "append_entry"']),
            (None, ['"action": "augment"']),
        ],
        # Attach/merge/refresh, and § Changing ONE entry (a `###` child).
        "Augmentation Lifecycle": [
            (None, ['"action": "augment"', '"merge"']),
            (None, ['"params_path"']),
            (None, ['"action": "update_entry"']),
            (None, ['"action": "rekey_prefix"']),
        ],
        # The three editing surfaces, § Choosing a mode and § The shrink guard (`###` children).
        # MISSES `edit_file` on a managed file, the surface it says to avoid.
        "Body Editing Surfaces": [
            (None, ['"action": "update"', '"body_edits"']),
            (None, ['"action": "update"', '"body"']),
            (None, ['"action": "update"', '"force"']),
        ],
        # The reference table and § doctor — the report's scope: any `librarian` call is a call of this table.
        "librarian(action=...) — Reference": [
            ("librarian", []),
        ],
        "doc — Event Log": [
            (None, ['"action": "event_create"']),
            (None, ['"action": "event_list"']),
        ],
        'doc(action="graph") — Relationship Map': [
            (None, ['"action": "graph"']),
            (None, ['"action": "link"']),
        ],
        "Archiving / Moving Trackers": [
            (None, ['"action": "move"']),
            (None, ['"action": "delete"']),
            (None, ['"status": "archived"']),
        ],
        # Common Mistakes spans every shape. Ordinary tool activity cannot show that
        # the reader used this troubleshooting section.
    },
}


# Topics with NO `SECTION_SIGNATURES` entry, each with the reason one cannot honestly be authored.
# Every registered topic is either in `SECTION_SIGNATURES` or here (`topics_unaccounted_for`), so
# "unmeasured" is never a silent state. Figures are from `probe_guide_injection.py` run over every
# transcript on this machine's three profiles on 2026-10-16 (3,094 transcript files, 2,411 unique
# sessions, 349 of them main sessions); they are a dated snapshot, not a constant.
#
# Three reasons recur and are different in kind:
#   NO POPULATION  -- the topic was never auto-injected, so no signature could be checked against a
#                     real transcript. A rule nothing can fire against is a guess wearing a
#                     measurement's name.
#   TOO SMALL      -- an undeclared topic of under 1 KB is delivered whole (`tracker-conventions`), so
#                     no split decision is left for a section-use signature to inform.
#   OUT OF SCOPE   -- injected, but its rules are carried by tools `scan_transcript` does not count.
#                     That scope (only doc/librarian/artifact calls) is load-bearing: matching
#                     signatures against any tool input once scored all six tracker-conventions
#                     sections at 100% from the single `create_file` that wrote this script.
#                     Widening it per topic was decided against on 2026-10-17: each tool added
#                     needs its own self-trigger control, and that work is not staffed.
UNMEASURABLE_TOPICS: dict[str, str] = {
    "tracker-conventions": (
        "TOO SMALL: an undeclared topic of under 1 KB is delivered whole, so no split decision "
        "is left for a section-use signature to inform."
    ),
    "error-handling": (
        "NO POPULATION: 0 injections in 2,411 sessions; it is pull-only (PULL_ONLY_GUIDE_TOPICS: "
        "authoring guidance for a contributor writing a tool, which no caller's tool call implies). "
        "Its rules (RecoverableError vs anyhow::bail) are code conventions with no call-level trace."
    ),
    "iron-laws-detail": (
        "NO POPULATION: 0 injections in 2,411 sessions; pull-only. Its six laws govern tool CHOICE "
        "(symbols over read_file, edit_code over edit_file, no pipe on run_command), so engagement "
        "is the ABSENCE of a forbidden call -- there is no call for a signature to match."
    ),
    "librarian-runtime": (
        "NO POPULATION: 0 injections in 2,411 sessions; pull-only by design (the spill-out half of "
        "`librarian`, which ends by naming it). Its sections describe catalog runtime behaviour "
        "(scope defaults, limits, where state lives), not a call a session makes."
    ),
    "untrusted-content": (
        "NO POPULATION: 0 injections in 2,411 sessions, and no trigger exists (PENDING BL-25 in "
        "PULL_ONLY_GUIDE_TOPICS). Its rules are a judgement about third-party text (a verdict of "
        "'unverifiable'), which leaves no structural call to match."
    ),
    "progressive-disclosure": (
        "OUT OF SCOPE (decided 2026-10-17: widening the tool scope needs its own self-trigger control per tool; not staffed): injected in 57% of all sessions and 78% of main sessions, "
        "so a population exists. Engagement is following @ref handles through read_file / grep / "
        "run_command, none of which `scan_transcript` counts. Would need a per-topic tool scope and its "
        "own self-trigger control; see docs/issues/archive/2026-09-24-residual-section-use-signatures-for-nine-topics.md."
    ),
    "symbol-navigation": (
        "OUT OF SCOPE (decided 2026-10-17: widening the tool scope needs its own self-trigger control per tool; not staffed): injected in 62% of all sessions. Engagement is symbols / "
        "references / call_graph with a name-path, none counted by `scan_transcript`; and its main "
        "rule (navigate instead of grep) is the ABSENCE of a grep, which no signature can match."
    ),
    "workspace-state": (
        "OUT OF SCOPE (decided 2026-10-17: widening the tool scope needs its own self-trigger control per tool; not staffed): injected in 10% of all sessions and 30% of main sessions. "
        "Engagement is `workspace` calls and the per-call `workspace=` pin, outside the mechanism "
        "tools `scan_transcript` counts. Would need a per-topic tool scope."
    ),
    "project-activation-bootstrap": (
        "OUT OF SCOPE: injected in 95% of sessions because it is the SESSION OPENER, delivered on the "
        "first guide-eligible call whatever that call is, so every later mechanism call would credit "
        "it by construction. Its phases direct memory / semantic_search / symbols work; only one "
        "fragment (`doc(find, kind=bug, status in [...])`) is a mechanism call."
    ),
}


# A `<!-- @seg NAME -->` line is an authoring marker that the build (`build.rs`) removes before the
# guide is served, so it is not a byte an agent reads. A local copy of `is_seg_marker` in
# `scripts/marker-only-diff.py` (the file name has a dash, so it is not importable): the rule of
# `classify` in `src/markdown/prompt_markers.rs`, with `NAME` not validated. Keep the three alike.
_SEG_PREFIX = "<!-- @seg "
_SEG_SUFFIX = " -->"
# Rust's `str::trim` strips Unicode White_Space and nothing else; Python's `str.strip()` also
# strips \x1c-\x1f, so the set is spelled out.
_RUST_WHITESPACE = (
    "\t\n\x0b\x0c\r \x85\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007"
    "\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000"
)


def is_seg_marker(line: str) -> bool:
    """True when the trimmed `line` is `<!-- @seg ... -->` with no other `<!--` inside."""
    trimmed = line.strip(_RUST_WHITESPACE)
    if not trimmed.startswith(_SEG_PREFIX):
        return False
    rest = trimmed[len(_SEG_PREFIX):]
    if not rest.endswith(_SEG_SUFFIX):
        return False
    return "<!--" not in rest[: -len(_SEG_SUFFIX)]


def read_guide(path: Path) -> str:
    """The guide as the model reads it: each `<!-- @box -->` line replaced by its text file.

    A segment moved into the box leaves only a `@seg` line and a `@box` line in the guide file,
    so a reader of the raw file sees no headings. The text file is found by the segment name,
    as `find_box_text` in `src/markdown/prompt_assembly.rs` finds it, and must be exactly one.
    A guide with no `@box` line is returned unchanged.
    """
    out: list[str] = []
    segment: str | None = None
    for line in path.read_text(encoding="utf-8").splitlines(keepends=True):
        trimmed = line.strip(_RUST_WHITESPACE)
        if is_seg_marker(line):
            segment = trimmed[len(_SEG_PREFIX): -len(_SEG_SUFFIX)].strip()
        elif trimmed == BOX_LINE and segment is not None:
            found = sorted(BOX_TEXT_DIR.glob(f"*/{segment}.md"))
            if len(found) != 1:
                raise FileNotFoundError(
                    f"{path.name}: segment `{segment}` has {len(found)} text files under {BOX_TEXT_DIR}"
                )
            out.append(found[0].read_text(encoding="utf-8"))
            continue
        out.append(line)
    return "".join(out)


def current_section_bytes(topic: str) -> dict[str, int]:
    """Section byte sizes of the guide AS THE MODEL READS IT NOW, `@seg` marker lines left out.

    Deliberately recomputed rather than read from the 2026-08-27 `guide_sections.json`:
    that snapshot has `tracker-conventions` at 34,333 B and the live topic measured
    39,106 B on 2026-08-31, so the frozen sizes would misweight a decomposition argument
    by ~14%. A probe that dates itself is worth more than one that inherits a number.

    FENCE-AWARE, and that is not a nicety. `tracker-conventions` § *Entry headings*
    contains a fenced worked example whose first line is literally

        ## <ID> — <title>          token, whitespace, dash (— – -), whitespace, text

    A naive line-start split treats it as a real heading: it invents a 12,124 B phantom
    section, STEALS those bytes from `Entry-level standard` (17,240 -> 5,116), and --
    having no signature rules -- reports the phantom as never engaged, i.e. a fabricated
    "31% of the topic is dead" pointing exactly the way an author hoping to split the
    file would want. Caught 2026-08-31 by the positive control, and by disagreeing with
    the frozen guide_sections.json on the SECTION COUNT (7 vs 8).

    The guide being measured documents this very trap for its own field detection:
    "a line inside a fenced code block is skipped -- a worked example teaching the
    syntax is never mistaken for a declaration, including the examples on this page."
    """
    path = GUIDE_DIR / f"{topic}.md"
    if not path.exists():
        return {}
    out: dict[str, int] = {}
    current = "(preamble)"
    buf: list[str] = []
    in_fence = False
    for line in read_guide(path).splitlines(keepends=True):
        if is_seg_marker(line):
            continue  # not a served byte, and not a section boundary (a marker sits above its `## `)
        stripped = line.lstrip()
        if stripped.startswith("```") or stripped.startswith("~~~"):
            in_fence = not in_fence
            buf.append(line)
            continue
        if line.startswith("## ") and not in_fence:
            out[current] = out.get(current, 0) + len("".join(buf).encode())
            current = line[3:].strip()
            buf = []
        else:
            buf.append(line)
    out[current] = out.get(current, 0) + len("".join(buf).encode())
    return out
def signatures_for(topic: str) -> dict[str, list[tuple[str | None, list[str]]]]:
    """The section rules authored for `topic`, keyed by section HEADING.

    `SECTION_SIGNATURES` is keyed `topic -> heading`, never by heading alone: headings collide
    across the ten guides (`Related` appears in four, `Anti-patterns` and `Path-relative
    annotation` in two, and `(preamble)` in all ten), so a heading-only key credits one topic's
    rule to another's section. docs/issues/archive/2026-09-24-residual-section-use-signatures-for-nine-topics.md
    """
    return SECTION_SIGNATURES.get(topic, {})


def topics_with_rules() -> list[str]:
    """Topics whose section headings intersect THEIR OWN `SECTION_SIGNATURES` entry.

    DERIVED, never hand-listed. `SECTION_SIGNATURES` is keyed by topic and then section HEADING,
    so the set of topics it can measure is a function of the guides on disk right now. A
    hand-maintained list here would be the same defect this function exists to guard --
    `cluster/selector-narrower-than-its-population`, whose sibling instance in this very
    file was `MECHANISM_TOOLS` going stale across a tool rename.

    A topic whose guide file is missing is left out of the result rather than crashing, but it
    is NOT thereby "no rules" -- `topics_with_missing_guide()` names those, and
    `refusal_for_topic()` refuses them with their own message.
    """
    out = []
    for t in TOPICS:
        try:
            sections = current_section_bytes(t)
        except (FileNotFoundError, OSError):
            continue
        if set(sections) & set(signatures_for(t)):
            out.append(t)
    return out
def topics_with_missing_guide() -> list[str]:
    """Registered topics whose guide file is absent or unreadable under `GUIDE_DIR`.

    The other half of `topics_with_rules()`'s `continue`: that function must keep skipping such a
    topic (it cannot be measured), but "cannot be measured because the file is gone" and "cannot
    be measured because no rule is keyed on its headings" are different defects with different
    fixes, so this reports the first apart from the second. A deleted guide used to present as a
    rules gap. docs/issues/archive/2026-09-24-residual-section-use-signatures-for-nine-topics.md
    """
    out = []
    for t in TOPICS:
        path = GUIDE_DIR / f"{t}.md"
        try:
            path.read_text(encoding="utf-8")
        except (FileNotFoundError, OSError):
            out.append(t)
    return out


def refusal_for_topic(topic: str) -> str | None:
    """The refusal message for `topic`, or None when it is measurable.

    A missing guide file and an unmatched rule set are refused with DIFFERENT messages: the
    first means a registered topic has no file behind it (restore the guide or drop the topic
    from TOPICS); the second means no SECTION_SIGNATURES key matches a heading of a guide that
    is there (author rules). Checked missing-first, because a missing file also has no rules.

    A topic that has no rules because they CANNOT be authored says so, with the reason
    (`UNMEASURABLE_TOPICS`), rather than reading as work not yet done.
    """
    if topic in topics_with_missing_guide():
        return (
            f"REFUSING to report on `{topic}`: its guide file is missing or unreadable -- "
            f"{GUIDE_DIR / (topic + '.md')} -- so there are no sections to measure. This is "
            f"NOT a rules gap: restore the guide, or remove `{topic}` from TOPICS if the "
            f"topic was retired."
        )
    measurable = topics_with_rules()
    if topic not in measurable:
        why = UNMEASURABLE_TOPICS.get(topic)
        return (
            f"REFUSING to report on `{topic}`: no SECTION_SIGNATURES rule matches "
            f"any section of that topic, so every section would score zero and the run "
            f"would report ~100% never-engaged by construction rather than by "
            f"measurement.\n"
            f"  topics with rules: {', '.join(measurable) if measurable else '(none)'}\n"
            + (
                f"  why `{topic}` has none, and why that is not an oversight: {why}\n"
                if why
                else f"  Authoring rules for `{topic}` is a separate change -- the guard is "
                f"the fix.\n"
            )
            + f"  docs/issues/archive/2026-09-03-section-use-probe-zeroes-every-untargeted-topic.md"
        )
    return None


def topics_unaccounted_for() -> list[str]:
    """Registered topics with neither authored rules NOR a recorded reason they have none.

    The population of this probe is `TOPICS`; each entry must be measurable or say why not.
    A topic in neither state is the original defect (`cluster/selector-narrower-than-its-population`)
    re-opening: a new guide registered in TOPICS that the probe silently cannot measure.
    """
    return [t for t in TOPICS if not signatures_for(t) and t not in UNMEASURABLE_TOPICS]


def iter_transcripts(profiles: list[str], roots: list[str] | None) -> list[tuple[str, Path]]:
    """Yield (profile-label, transcript-path).

    Default: this machine's three Claude Code profile dirs. With --roots, any directory
    tree instead -- e.g. a copy of another machine's transcripts, which is how the
    second-observer check is run without needing that machine to hold this script.
    The label is the root's own directory name, so `.../transcripts/{main,sdd,kat}`
    self-labels correctly.
    """
    out: list[tuple[str, Path]] = []
    if roots:
        for r in roots:
            root = Path(r).expanduser()
            if root.is_dir():
                label = root.name
                out.extend((label, p) for p in root.rglob("*.jsonl"))
        return out
    home = Path.home()
    for prof in profiles:
        root = home / prof / "projects"
        if root.is_dir():
            out.extend((prof, p) for p in root.rglob("*.jsonl"))
    return out


def blocks(msg) -> list:
    """message.content is a string OR a list of blocks (parsing contract)."""
    if isinstance(msg, dict):
        c = msg.get("content")
        if isinstance(c, list):
            return c
        if isinstance(c, str):
            return [{"type": "text", "text": c}]
    return []


def scan_transcript(path: Path, topic: str, profile: str = "?") -> dict | None:
    """Return per-session record, or None if the topic was never injected here."""
    marker = opening_pattern(topic)
    try:
        raw = path.read_bytes()
    except OSError:
        return None
    # Fast reject: only fully parse transcripts that mention an opening form at all. Both forms
    # share the prefix and the ` — first call` wording; `marker` does the exact match below.
    if opening_prefix(topic).encode() not in raw or " — first call".encode() not in raw:
        return None

    injections: list[dict] = []
    discussion_mentions = 0
    # Session start from the transcript's own first `timestamp`, NOT from mtime --
    # mtime is a property of the file, and a copied corpus may not preserve it.
    session_date: str | None = None
    # (line_index, tool_name, serialized_input) for every assistant tool_use
    tool_uses: list[tuple[int, str, str]] = []

    for idx, line in enumerate(raw.splitlines()):
        if not line.strip():
            continue
        try:
            d = json.loads(line)
        except (json.JSONDecodeError, UnicodeDecodeError):
            continue
        if session_date is None and d.get("timestamp"):
            session_date = str(d["timestamp"])[:10]
        typ = d.get("type")
        msg = d.get("message")
        if typ == "assistant":
            for b in blocks(msg):
                if isinstance(b, dict) and b.get("type") == "tool_use":
                    # Structural skeleton only -- see strip_prose.
                    tool_uses.append(
                        (
                            idx,
                            b.get("name", ""),
                            json.dumps(strip_prose(b.get("input", {})), ensure_ascii=False),
                        )
                    )
                elif isinstance(b, dict) and b.get("type") == "text":
                    if marker.search(b.get("text") or ""):
                        discussion_mentions += 1  # trap 3
        elif typ == "user":
            for b in blocks(msg):
                if not isinstance(b, dict):
                    continue
                if b.get("type") == "tool_result":
                    content = b.get("content")
                    text = (
                        content
                        if isinstance(content, str)
                        else " ".join(
                            x.get("text", "")
                            for x in content
                            if isinstance(x, dict)
                        )
                        if isinstance(content, list)
                        else ""
                    )
                    n = len(marker.findall(text))  # one injection per opening, whichever form (whole or section)
                    for _ in range(n):
                        injections.append({"line": idx})
                elif b.get("type") == "text" and marker.search(b.get("text") or ""):
                    discussion_mentions += 1  # trap 3

    if not injections:
        return None

    first_inj = min(i["line"] for i in injections)
    after = [
        (i, n, s) for (i, n, s) in tool_uses if i > first_inj and is_mechanism_tool(n)
    ]

    engaged: dict[str, int] = {}
    evidence: dict[str, list[str]] = {}
    for section, rules in signatures_for(topic).items():
        hits = 0
        ev: list[str] = []
        for _, name, struct in after:
            for want_tool, subs in rules:
                if want_tool is not None and want_tool not in name:
                    continue
                if all(s in struct for s in subs) if subs else True:
                    hits += 1
                    if len(ev) < 3:
                        ev.append(f"{name} ~ {want_tool or '*'}:{subs} -- {struct[:150]}")
                    break
        engaged[section] = hits
        evidence[section] = ev

    return {
        "path": str(path),
        "sid": path.stem,
        "profile": profile,
        "project": str(path.parent.name),
        # Claude Code writes subagent transcripts to <project>/<session-uuid>/subagents/.
        # They are a DIFFERENT POPULATION and must never be blended -- see report().
        "kind": "subagent" if "/subagents/" in str(path) else "main",
        "mtime": int(path.stat().st_mtime),
        "session_date": session_date or "?",
        "injections": len(injections),
        "discussion_mentions": discussion_mentions,
        "mechanism_calls_after_first_injection": len(after),
        "engaged": engaged,
        "evidence": evidence,
    }


def frame_attrition() -> None:
    """Why a disk scan is NOT a re-read of the 2026-08-27 frame."""
    if not FROZEN_FRAME.exists():
        print(f"frozen frame not found at {FROZEN_FRAME}", file=sys.stderr)
        return
    frame = json.loads(FROZEN_FRAME.read_text())
    tc = [s for s in frame if "tracker-conventions" in (s.get("topics") or {})]
    alive = [s for s in tc if os.path.exists(s["path"])]
    print("FROZEN FRAME (2026-08-27) vs DISK TODAY -- tracker-conventions sessions")
    print(f"  in frame: {len(tc)}   still on disk: {len(alive)}   gone: {len(tc) - len(alive)}")
    print()
    print("  survival by profile:")
    for p in sorted({s["profile"] for s in tc}):
        a = sum(1 for s in alive if s["profile"] == p)
        t = sum(1 for s in tc if s["profile"] == p)
        print(f"    {p:<14s} {a:>3d}/{t:<3d}  {a / t * 100:5.1f}%")
    av = [s["topics"]["tracker-conventions"] for s in alive]
    gv = [s["topics"]["tracker-conventions"] for s in tc if not os.path.exists(s["path"])]
    if av and gv:
        print()
        print("  injections per session (the guide-heavy tail is what died):")
        print(f"    alive: n={len(av)} mean={sum(av) / len(av):.2f} max={max(av)}")
        print(f"    gone : n={len(gv)} mean={sum(gv) / len(gv):.2f} max={max(gv)}")
    print()
    print("  => attrition is STRUCTURED. Drawing from survivors is a convenience sample,")
    print("     not the frame. Use a freshly built frame and report it as its own period.")


def report(
    records: list[dict],
    sizes: dict[str, int],
    label: str,
    ruled: "set[str] | None" = None,
) -> None:
    """One population's table. NEVER call this on main+subagent blended.

    Measured 2026-08-31: blending them yields 71.7% never-engaged, which coincidentally
    matches the 2026-08-27 agent-scored study's 71% for this topic and reads as a
    striking cross-instrument convergence. Split, main sessions are 54.7% and subagents
    88.7% -- so the "agreement" was an artifact of mixing two populations that behave
    nothing alike. That near-miss is why the split is in the instrument rather than in
    the reader's discipline.

    `ruled` is the set of sections that HAVE signatures. Only those are scored: an unruled
    section reads 0 engaged whatever the sessions did, so counting its bytes as "never
    engaged" would put a figure produced by construction into the headline percentage -- the
    defect the refusal guard exists for, one level down. Unruled sections are named, with their
    bytes, instead. `None` scores every section (the pre-2026-10-16 behaviour).
    """
    n = len(records)
    scored = {
        s: b for s, b in sizes.items() if ruled is None or s in ruled or s == "(preamble)"
    }
    total_bytes = sum(scored.values())
    real = [s for s in scored if s != "(preamble)"]
    print(f"\n=== {label}  (n={n} sessions) ===")
    if n == 0:
        print("  none -- a statement about the scan, not the world. Check --profiles/--since.")
        return
    engaged_bytes = sum(
        sum(sizes[s] for s in real if r["engaged"].get(s, 0) > 0) for r in records
    )
    delivered = n * total_bytes
    print(f"{'section':<50s} {'bytes':>7s} {'%B':>5s} {'sess':>5s} {'%sess':>6s}")
    print("-" * 78)
    for section in sorted(real, key=lambda s: -sizes[s]):
        eng = sum(1 for r in records if r["engaged"].get(section, 0) > 0)
        print(
            f"{section[:49]:<50s} {sizes[section]:>7,d} "
            f"{sizes[section] / total_bytes * 100:>4.1f}% {eng:>5d} {eng / n * 100:>5.0f}%"
        )
    per = [sum(1 for s in real if r["engaged"].get(s, 0) > 0) for r in records]
    print(
        f"  delivered {delivered:,} B; never engaged "
        f"{delivered - engaged_bytes:,} B ({(delivered - engaged_bytes) / delivered * 100:.1f}%)"
    )
    print(
        f"  sections engaged per session: median {sorted(per)[n // 2]} of {len(real)}; "
        f"{per.count(0)}/{n} engaged NOTHING"
    )
    dead = [s for s in real if not any(r["engaged"].get(s, 0) for r in records)]
    if dead:
        print(f"  engaged by ZERO sessions: {', '.join(s[:38] for s in dead)}")
    unscored = [s for s in sizes if s not in scored and s != "(preamble)"]
    if unscored:
        print(
            f"  NOT SCORED (no signature -- a zero would be about the rules, not the sessions): "
            f"{', '.join(f'{s[:34]} ({sizes[s]:,} B)' for s in unscored)}"
        )
    print(
        "  NOTE: 'delivered' = sessions x scored-section bytes, i.e. it ASSUMES whole-topic delivery. "
        "A topic delivered by section (`librarian`) or by pointer received fewer bytes, "
        "so 'never engaged' is an upper bound "
        "on waste, not a measurement of it."
    )



def main() -> int:
    ap = argparse.ArgumentParser(
        description="Which sections of an injected guide topic do sessions go on to engage?",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=__doc__,
    )
    ap.add_argument("--topic", default="librarian", choices=TOPICS)
    ap.add_argument("--profiles", nargs="*", default=PROFILES)
    ap.add_argument(
        "--roots",
        nargs="*",
        help="scan these directory trees instead of this machine's profile dirs "
        "(e.g. a copy of another machine's transcripts). Label = each root's dir name.",
    )
    ap.add_argument(
        "--machine-label",
        help="what to call the machine these transcripts came FROM. Set it whenever "
        "--roots points at another machine's copy, or the report will claim this host.",
    )
    ap.add_argument("--since", help="only sessions with mtime on/after YYYY-MM-DD")
    ap.add_argument(
        "--split-at",
        metavar="YYYY-MM-DD",
        help="report each population split at this SESSION-START date (from the "
        "transcript's own first timestamp, not mtime). Read the stratification "
        "warning it prints before calling a difference a regime effect.",
    )
    ap.add_argument("--session", help="restrict to one session id (positive control)")
    ap.add_argument(
        "--kind",
        default="all",
        choices=["main", "subagent", "all"],
        help="which population to report (default all, reported SEPARATELY, never blended)",
    )
    ap.add_argument("--frame-attrition", action="store_true", help="show why the frozen frame is unusable")
    ap.add_argument(
        "--explain",
        action="store_true",
        help="print the matching call for every non-zero, so each can be audited by hand",
    )
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    if args.frame_attrition:
        frame_attrition()
        return 0

    # REFUSE rather than trust a hand list nobody re-checked. Skipped (not refused) when
    # there is no live binary to ask -- see `live_tool_names`'s docstring for why offline
    # transcript analysis, this script's actual job, must not be blocked by a missing build.
    # docs/issues/archive/2026-09-24-residual-mechanism-tools-from-served-registry.md
    live = live_tool_names()
    if live is not None:
        problems = mechanism_tools_registry_problems(live)
        if problems:
            print(
                "REFUSING to run: MECHANISM_TOOLS disagrees with the served registry a "
                "live binary just answered for --\n  "
                + "\n  ".join(problems)
                + "\n  Fix scripts/probe_guide_section_use.py's MECHANISM_TOOLS (and, if "
                "the boundedness check fired, is_mechanism_tool's substring test) before "
                "trusting this probe's output again.",
                file=sys.stderr,
            )
            return 2

    # REFUSE rather than report. `--topic` accepts all ten registered topics, but
    # `SECTION_SIGNATURES` is keyed by topic and then section HEADING, and only
    # `librarian` has an entry. For any other topic the two key sets
    # are disjoint, so `r["engaged"].get(section, 0)` returns 0 for every section of
    # every session and the report reads `100.0% never engaged` -- a confident figure
    # produced by CONSTRUCTION rather than by measurement, exit 0, no warning.
    #
    # The guard is the fix, and authoring signatures for another topic is a separate
    # change. Shipping signatures without this guard would leave the next eight topics
    # silently broken, which is the trap that made this defect worth filing.
    # docs/issues/archive/2026-09-03-section-use-probe-zeroes-every-untargeted-topic.md
    #
    # A missing guide file is refused DISTINCTLY from "no rule matches" (`refusal_for_topic`):
    # the first is a registered topic with no file behind it, not a rules gap.
    # docs/issues/archive/2026-09-24-residual-section-use-signatures-for-nine-topics.md
    refusal = refusal_for_topic(args.topic)
    if refusal is not None:
        print(refusal, file=sys.stderr)
        return 2
    # A missing guide for some OTHER registered topic does not block this run, but it is drift
    # worth seeing rather than a silent `continue`.
    for gone in topics_with_missing_guide():
        print(f"warning: guide file for registered topic `{gone}` is missing or unreadable", file=sys.stderr)

    since_ts = None
    if args.since:
        import datetime as dt

        since_ts = dt.datetime.strptime(args.since, "%Y-%m-%d").timestamp()

    records = []
    for profile, path in iter_transcripts(args.profiles, args.roots):
        if args.session and args.session not in path.stem:
            continue
        rec = scan_transcript(path, args.topic, profile)
        if rec is None:
            continue
        if since_ts and rec["mtime"] < since_ts:
            continue
        records.append(rec)

    sizes = current_section_bytes(args.topic)
    total_bytes = sum(sizes.values())

    if args.json:
        print(
            json.dumps(
                {
                    "topic": args.topic,
                    "machine": args.machine_label or os.uname().nodename,
                    "profiles": args.roots or args.profiles,
                    "guide_from_checkout": os.uname().nodename,
                    "guide_bytes": total_bytes,
                    "sections": sizes,
                    "sessions": records,
                },
                indent=1,
            )
        )
        return 0

    n = len(records)
    print(f"TOPIC: {args.topic}   sessions with >=1 injection: {n}")
    print(f"guide on disk NOW: {total_bytes:,} B across {len(sizes)} sections")
    # Name the rule-set's scope on EVERY run, not only when it is empty. Per
    # docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md: a zero that is
    # suspicious must name the scope examined. An unruled section reports zero
    # engagement whatever the sessions did, so the reader needs the denominator of
    # RULES beside the denominator of bytes.
    ruled = sorted(set(sizes) & set(signatures_for(args.topic)))
    print(
        f"rule-set scope: {len(ruled)} of {len(sizes)} sections of this topic have "
        f"SECTION_SIGNATURES rules -- a zero on an UNRULED section is a statement "
        f"about the rules, not about the sessions"
    )
    machine = args.machine_label or os.uname().nodename
    print(f"transcripts from: {machine}   scanned: {' '.join(args.roots or args.profiles)}")
    if args.roots:
        # The sessions saw THAT machine's guide; the byte sizes above are THIS
        # checkout's. Comparable only if both are near the same commit -- say so.
        print(f"  NOTE: section bytes computed from the checkout on {os.uname().nodename}, "
              f"not from whatever guide those sessions actually received.")
    if since_ts:
        print(f"filter: mtime >= {args.since}")
    if n == 0:
        print("\nno sessions matched -- this is a statement about the scan, not the world.")
        print("check --profiles and --since before reading it as absence.")
        return 0

    mains = [r for r in records if r["kind"] == "main"]
    subs = [r for r in records if r["kind"] == "subagent"]
    cut = args.split_at
    slices = (
        (lambda rs, base: [(rs, base)])
        if not cut
        else (
            lambda rs, base: [
                ([r for r in rs if r["session_date"] < cut], f"{base}  < {cut}"),
                ([r for r in rs if r["session_date"] >= cut], f"{base}  >= {cut}"),
            ]
        )
    )
    if args.kind in ("main", "all"):
        for rs, lab in slices(mains, "MAIN sessions"):
            report(rs, sizes, lab, set(ruled))
    if args.kind in ("subagent", "all"):
        for rs, lab in slices(subs, "SUBAGENT sessions"):
            report(rs, sizes, lab, set(ruled))
    if args.kind == "all":
        print("\n(DIFFERENT POPULATIONS -- do not average them; see report()'s docstring)")
    if cut:
        print(
            "\nBEFORE reading a period difference as a REGIME effect, stratify by project.\n"
            "  Measured 2026-08-31 across the 2026-08-27 section-grain ship, main sessions:\n"
            "  the aggregate moved 49.0% -> 34.4%, but codescout-project sessions moved\n"
            "  28.0% -> 27.5% while the codescout SHARE moved 38% -> 57%. The aggregate\n"
            "  shift was MIX, not regime -- project drives more variance here than time.\n"
            "  (Mechanically expected: tracker-conventions declares no `serves:`, so it is\n"
            "  delivered whole in every regime. Prediction and measurement agree.)"
        )

    if args.explain:
        print()
        print("EVIDENCE for every non-zero (audit these -- non-zeros are an upper bound):")
        for r in records:
            shown = {s: e for s, e in r["evidence"].items() if e}
            if not shown:
                continue
            print(f"\n  {r['sid'][:8]} [{r['profile']}/{r['kind']}] {r['project'][:40]}")
            for section, ev in shown.items():
                print(f"    {section[:60]}  (x{r['engaged'][section]})")
                for line in ev:
                    print(f"      - {line}")

    print()
    print("profiles:", dict(collections.Counter(r["profile"] for r in records)))
    print("REMINDER: zeros are strong evidence, non-zeros are an upper bound. "
          "See the module docstring.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
