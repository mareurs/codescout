"""Coverage for the `(topic, heading)` keying of scripts/probe_guide_section_use.py's signatures.

docs/issues/archive/2026-09-24-residual-section-use-signatures-for-nine-topics.md. Before this,
`SECTION_SIGNATURES` was keyed by section HEADING alone, so a rule authored for one topic's
section would be credited to any other topic's section sharing the heading (`Related` is in four
guides, `(preamble)` in all ten), and the only measurable topic was whichever one the keys
happened to spell. These cases fabricate guides and transcripts so each failure is reproducible
without the real corpus.

NOT run by `scripts/gate.sh` or CI (nothing runs `tests/test_*.py`; see
`tests/python_test_entry_guard.rs`). Run by hand: `python3 -I tests/test_probe_section_signatures.py`.
"""

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
import sys


SCRIPT = Path(__file__).resolve().parents[1] / "scripts/probe_guide_section_use.py"
SPEC = importlib.util.spec_from_file_location("probe_guide_section_use_sigs", SCRIPT)
probe = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = probe
SPEC.loader.exec_module(probe)


class SignaturesAreKeyedByTopic(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self._saved = probe.GUIDE_DIR
        probe.GUIDE_DIR = Path(self._tmp.name)
        self.addCleanup(setattr, probe, "GUIDE_DIR", self._saved)

    def _write(self, topic, heading):
        (probe.GUIDE_DIR / f"{topic}.md").write_text(
            f"# t\n\n## {heading}\n\nbody\n", encoding="utf-8"
        )

    def test_another_topics_heading_does_not_make_a_topic_measurable(self):
        # `Filter Syntax` is a librarian heading with rules. A guide of a
        # DIFFERENT topic that happens to carry the same heading must not inherit them: under the
        # old heading-only key it did, and the run would have scored it with another topic's rules.
        self._write("error-handling", "Filter Syntax")
        self._write("librarian", "Filter Syntax")

        self.assertEqual(["librarian"], probe.topics_with_rules())
        self.assertIsNotNone(probe.refusal_for_topic("error-handling"))
        self.assertIsNone(probe.refusal_for_topic("librarian"))

    def test_a_heading_shared_by_two_topics_is_ruled_only_where_a_rule_is_keyed(self):
        probe.SECTION_SIGNATURES["error-handling"] = {}
        self.addCleanup(probe.SECTION_SIGNATURES.pop, "error-handling", None)
        probe.SECTION_SIGNATURES["librarian"]["Related"] = [(None, ['"action": "get"'])]
        self.addCleanup(probe.SECTION_SIGNATURES["librarian"].pop, "Related", None)
        self._write("librarian", "Related")
        self._write("workspace-state", "Related")

        self.assertEqual(["librarian"], probe.topics_with_rules())

    def test_every_rule_key_names_a_real_heading_of_its_own_guide(self):
        # The converse guard: a guide heading renamed or deleted strands its rules, which then
        # score a section that no longer exists -- silently, since nothing else reads the key.
        probe.GUIDE_DIR = self._saved
        for topic, rules in probe.SECTION_SIGNATURES.items():
            headings = set(probe.current_section_bytes(topic))
            stale = sorted(set(rules) - headings)
            self.assertEqual([], stale, f"{topic}: rule keys with no heading in the guide")


class SectionBytesIgnoreSegMarkers(unittest.TestCase):
    """`@seg` lines are for the author and never ship, so they add no byte to a section."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self._saved = probe.GUIDE_DIR
        probe.GUIDE_DIR = Path(self._tmp.name)
        self.addCleanup(setattr, probe, "GUIDE_DIR", self._saved)

    def _sizes(self, text):
        (probe.GUIDE_DIR / "t.md").write_text(text, encoding="utf-8")
        return probe.current_section_bytes("t")

    PLAIN = "intro\n\n## One\nalpha\n\n## Two\nbeta\n"
    MARKED = (
        "<!-- @seg intro -->\nintro\n\n"
        "<!-- @seg one-head -->\n## One\nalpha\n\n"
        "<!-- @seg two-head -->\n  <!-- @seg two-body -->\r\n## Two\nbeta\n"
        "```\n<!-- @seg in-fence -->\n```\n"
    )

    def test_a_marker_line_adds_no_byte_and_does_not_shift_a_section(self):
        plain = self._sizes(self.PLAIN)
        marked = self._sizes(self.MARKED)
        # `Two` also holds the three-line fence added to the marked text: 4 + 4 bytes.
        self.assertEqual(plain["(preamble)"], marked["(preamble)"])
        self.assertEqual(plain["One"], marked["One"])
        self.assertEqual(plain["Two"] + len("```\n```\n"), marked["Two"])
        self.assertEqual(sum(plain.values()) + len("```\n```\n"), sum(marked.values()))

    def test_a_line_that_only_looks_like_a_marker_still_counts(self):
        for line in ("<!-- @seg -->", "<!--@seg a -->", "see <!-- @seg a --> here"):
            text = f"## One\n{line}\n"
            self.assertEqual({"(preamble)": 0, "One": len(f"{line}\n".encode())}, self._sizes(text), line)

    def test_the_live_guides_measure_as_their_stripped_text_does(self):
        for path in sorted(self._saved.glob("*.md")):
            raw = probe.read_guide(path)
            kept = "".join(
                l for l in raw.splitlines(keepends=True) if not probe.is_seg_marker(l)
            )
            probe.GUIDE_DIR = self._saved
            measured = probe.current_section_bytes(path.stem)
            probe.GUIDE_DIR = Path(self._tmp.name)
            self.assertEqual(self._sizes(kept), measured, path.name)


class EveryRegisteredTopicIsAccountedFor(unittest.TestCase):
    def test_every_topic_is_ruled_or_has_a_recorded_reason(self):
        self.assertEqual([], probe.topics_unaccounted_for())

    def test_a_newly_registered_topic_is_reported_as_unaccounted_for(self):
        # Without this the guard above could be an always-empty list.
        probe.TOPICS.append("a-brand-new-guide")
        self.addCleanup(probe.TOPICS.remove, "a-brand-new-guide")

        self.assertEqual(["a-brand-new-guide"], probe.topics_unaccounted_for())

    def test_no_topic_is_both_ruled_and_declared_unmeasurable(self):
        both = [t for t in probe.UNMEASURABLE_TOPICS if probe.signatures_for(t)]
        self.assertEqual([], both)

    def test_unmeasurable_reasons_name_their_kind_and_say_something(self):
        for topic, why in probe.UNMEASURABLE_TOPICS.items():
            self.assertIn(topic, probe.TOPICS)
            self.assertTrue(
                why.startswith(("NO POPULATION", "OUT OF SCOPE", "TOO SMALL")),
                f"{topic}: a reason must open with its kind, got {why[:40]!r}",
            )
            self.assertGreater(len(why), 80, topic)
    DECIDED = (
        "OUT OF SCOPE (decided 2026-10-17: widening the tool scope needs its own "
        "self-trigger control per tool; not staffed)"
    )

    def test_the_three_tool_scope_topics_carry_the_decided_reason_not_a_pending_one(self):
        # The user decided 2026-10-17 not to widen scan_transcript's tool scope. A reason that
        # still reads "decision pending" would send the next reader to wait on a decision that
        # was made. Per topic, so a topic left on the old text fails by name.
        for topic in ("progressive-disclosure", "symbol-navigation", "workspace-state"):
            why = probe.UNMEASURABLE_TOPICS[topic]
            self.assertTrue(why.startswith(self.DECIDED), f"{topic}: got {why[:60]!r}")
            # ... and the reader of a refusal sees it, not only the table.
            self.assertIn(self.DECIDED, probe.refusal_for_topic(topic))
        for topic, why in probe.UNMEASURABLE_TOPICS.items():
            self.assertNotIn("decision pending", why, topic)


    def test_the_refusal_carries_the_reason_for_an_unmeasurable_topic_only(self):
        with_reason = probe.refusal_for_topic("iron-laws-detail")
        self.assertIsNotNone(with_reason)
        self.assertIn(probe.UNMEASURABLE_TOPICS["iron-laws-detail"], with_reason)
        # Twin: a ruled topic is not refused at all, so the reason cannot leak onto it.
        self.assertIsNone(probe.refusal_for_topic("librarian"))
        # And a topic with no signatures carries its own recorded reason, not another's.
        why = probe.UNMEASURABLE_TOPICS["tracker-conventions"]
        self.assertIn(why, probe.refusal_for_topic("tracker-conventions"))
        self.assertNotIn(why, with_reason)


class ScanUsesThePerTopicRules(unittest.TestCase):
    """Drive `scan_transcript` with a fabricated transcript, per the parsing contract."""

    OPENING = (
        "<!-- auto-injected get_guide('librarian') § Filter Syntax — first call this "
        "session that serves this section. Do NOT re-call get_guide for it. -->"
    )

    def _transcript(self, *tool_uses):
        lines = [
            {
                "type": "user",
                "timestamp": "2026-10-16T00:00:00Z",
                "message": {
                    "content": [
                        {"type": "tool_result", "content": [{"type": "text", "text": self.OPENING}]}
                    ]
                },
            }
        ]
        for name, inp in tool_uses:
            lines.append(
                {
                    "type": "assistant",
                    "message": {"content": [{"type": "tool_use", "name": name, "input": inp}]},
                }
            )
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        path = Path(d.name) / "s.jsonl"
        path.write_text(
            "\n".join(json.dumps(x, ensure_ascii=False) for x in lines), encoding="utf-8"
        )
        return path

    def test_a_filtered_find_after_the_injection_engages_filter_syntax(self):
        path = self._transcript(
            ("mcp__codescout__doc", {"action": "find", "filter": {"kind": {"eq": "bug"}}})
        )

        rec = probe.scan_transcript(path, "librarian")

        self.assertIsNotNone(rec)
        self.assertEqual(1, rec["engaged"]["Filter Syntax"])
        self.assertEqual(0, rec["engaged"]["doc — Event Log"])

    def test_the_same_words_in_a_non_mechanism_write_engage_nothing(self):
        # The self-trigger control this probe's zeros depend on: an agent WRITING about the
        # filter syntax (create_file) is not operating the librarian.
        path = self._transcript(
            ("mcp__codescout__create_file", {"path": "x.md", "content": '"action": "find" "filter"'})
        )

        rec = probe.scan_transcript(path, "librarian")

        self.assertIsNotNone(rec)
        self.assertEqual(0, sum(rec["engaged"].values()))

    def test_a_call_before_the_injection_does_not_count(self):
        path = self._transcript()  # the injection is line 0; add a call that precedes nothing
        lines = path.read_text(encoding="utf-8").split("\n")
        pre = json.dumps(
            {
                "type": "assistant",
                "message": {
                    "content": [
                        {
                            "type": "tool_use",
                            "name": "mcp__codescout__doc",
                            "input": {"action": "event_list"},
                        }
                    ]
                },
            },
            ensure_ascii=False,
        )
        # Put the call BEFORE the injection line.
        path.write_text("\n".join([pre] + lines), encoding="utf-8")

        rec = probe.scan_transcript(path, "librarian")

        self.assertIsNotNone(rec)
        self.assertEqual(0, rec["engaged"]["doc — Event Log"])

    def test_a_topic_with_rules_is_scored_only_with_its_own_rules(self):
        # The same transcript scanned as `tracker-conventions` is None: no tracker-conventions
        # injection in it, so a `librarian` rule cannot leak across the topic boundary.
        path = self._transcript(("mcp__codescout__doc", {"action": "find", "filter": {}}))

        self.assertIsNone(probe.scan_transcript(path, "tracker-conventions"))


class ReportScoresOnlyRuledSections(unittest.TestCase):
    def test_unruled_sections_are_named_not_counted_as_never_engaged(self):
        import contextlib
        import io

        sizes = {"(preamble)": 100, "Ruled": 1000, "Unruled": 9000}
        rec = {"engaged": {"Ruled": 0}}
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            probe.report([rec], sizes, "t", {"Ruled"})
        out = buf.getvalue()

        # 100 (preamble) + 1000 (ruled), NOT the 9,000 B section nothing could score.
        self.assertIn("delivered 1,100 B", out)
        self.assertIn("NOT SCORED", out)
        self.assertIn("Unruled (9,000 B)", out)


class AGuideIsReadAsTheModelReadsIt(unittest.TestCase):
    """A segment moved into the box leaves a `@box` line in the guide file; the probe must read the text."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.box = self.root / "box"
        (self.box / "2026-12-14-a-moved-segment").mkdir(parents=True)
        self._saved = (probe.GUIDE_DIR, probe.BOX_TEXT_DIR)
        probe.GUIDE_DIR, probe.BOX_TEXT_DIR = self.root, self.box
        self.addCleanup(lambda: setattr(probe, "GUIDE_DIR", self._saved[0]))
        self.addCleanup(lambda: setattr(probe, "BOX_TEXT_DIR", self._saved[1]))

    def _guide(self, text):
        (self.root / "g.md").write_text(text, encoding="utf-8")
        return self.root / "g.md"

    def test_a_box_line_is_replaced_by_the_text_file_of_its_segment(self):
        (self.box / "2026-12-14-a-moved-segment" / "moved.md").write_text("## Moved\n\nbody\n", encoding="utf-8")
        path = self._guide("<!-- @seg kept -->\n## Kept\n\nx\n<!-- @seg moved -->\n<!-- @box -->\n")

        self.assertEqual(
            probe.read_guide(path),
            "<!-- @seg kept -->\n## Kept\n\nx\n<!-- @seg moved -->\n## Moved\n\nbody\n",
        )

    def test_the_section_sizes_count_the_bytes_of_the_moved_text(self):
        (self.box / "2026-12-14-a-moved-segment" / "moved.md").write_text("## Moved\n\nbody\n", encoding="utf-8")
        (self.root / "t.md").write_text("<!-- @seg moved -->\n<!-- @box -->\n", encoding="utf-8")

        self.assertEqual(probe.current_section_bytes("t"), {"(preamble)": 0, "Moved": len("\nbody\n")})

    def test_a_box_segment_with_no_text_file_is_refused_not_read_as_empty(self):
        path = self._guide("<!-- @seg absent -->\n<!-- @box -->\n")

        with self.assertRaises(FileNotFoundError):
            probe.read_guide(path)

    def test_a_guide_with_no_box_line_is_returned_unchanged(self):
        text = "<!-- @seg a -->\n## A\n\nbody\n"

        self.assertEqual(probe.read_guide(self._guide(text)), text)


if __name__ == "__main__":
    unittest.main()
