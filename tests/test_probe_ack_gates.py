"""scripts/probe_ack_gates.py: the registry classifies a row by its class, and a new refusal is never dropped."""
import importlib.util
import json
import sqlite3
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "probe_ack_gates.py"
spec = importlib.util.spec_from_file_location("probe_ack_gates", SCRIPT)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


def answer(env):
    return json.dumps([{"type": "text", "text": json.dumps(env)}])


class RegistryTests(unittest.TestCase):
    def test_self_test_passes(self):
        self.assertEqual(probe.self_test(), 0)

    def test_every_gate_has_a_known_class_and_a_way_to_be_recognised(self):
        for g in probe.GATES:
            self.assertIn(g.cls, {"ack", "flag", "activate", "redirect", "validation"}, g.id)
            self.assertTrue(g.families or g.held, g.id)

    def test_no_two_gates_claim_one_family(self):
        families = [f for g in probe.GATES for f in g.families]
        self.assertEqual(len(families), len(set(families)))

    def test_a_gate_with_no_override_is_never_class_ack_or_flag(self):
        for g in probe.GATES:
            if g.override == "-":
                self.assertIn(g.cls, {"redirect", "validation"}, g.id)

    def test_a_read_past_a_symbol_is_a_flag_gate(self):
        gate, _, kind = probe.classify("read_file", "recoverable_error", "il1_read_overlaps_symbol", "m", None)
        self.assertEqual((gate, kind), ("il1-read-symbol", "refused"))
        self.assertEqual(probe.BY_FAMILY["il1_read_overlaps_symbol"].cls, "flag")

    def test_an_unknown_refusal_is_reported_not_dropped(self):
        gate, handle, kind = probe.classify("grep", "error", "never_seen", "m", None)
        self.assertEqual((gate, handle, kind), ("never_seen", None, "unregistered"))

    def test_a_success_with_no_hold_is_not_a_gate(self):
        self.assertEqual(probe.classify("grep", "success", None, None, answer({"matches": 1}))[2], "")

    def test_a_pending_ack_nested_in_command_output_is_not_a_hold(self):
        out = answer({"exit_code": 1, "stdout": '{"pending_ack":"@ack_00000001"}'})
        self.assertIsNone(probe.held_of(out))

    def test_a_truncated_answer_still_yields_its_handle(self):
        cut = json.dumps([{"text": '{"pending_ack":"@ack_0000000f","reason":"rm wi'}])
        self.assertEqual(probe.held_of(cut), ("@ack_0000000f", ""))

    def test_a_handle_sent_back_in_any_of_its_three_params_is_a_redemption(self):
        for key in ("ack", "command", "path"):
            self.assertEqual(probe.redeemed_handle("t", json.dumps({key: "@ack_0000000a"})), "@ack_0000000a")
        self.assertIsNone(probe.redeemed_handle("t", json.dumps({"command": "ls @ack_0000000a"})))

    def test_an_empty_database_gives_zero_not_a_crash(self):
        con = sqlite3.connect(":memory:")
        con.execute(
            "CREATE TABLE tool_calls (id INTEGER PRIMARY KEY, tool_name TEXT, called_at TEXT, outcome TEXT,"
            " session_id TEXT, err_family TEXT, error_msg TEXT, output_json TEXT, input_json TEXT)"
        )
        res = probe.analyze(con)
        self.assertEqual((res["mcp_calls"], res["gates"]), (0, {}))


if __name__ == "__main__":
    unittest.main()
