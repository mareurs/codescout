"""The field probes of A-68 and A-69, run against a temporary profile tree (HOME points at it)."""

import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = pathlib.Path(__file__).resolve().parent.parent / "scripts"
MAIN = "-home-marius-work-claude-codescout"
WORKTREE = MAIN + "--worktrees-demo"
TABLES = ("main checkout", "linked worktrees", "main + linked worktrees")


def use(uid, name, **inp):
    return {
        "timestamp": "2026-01-01T12:00:00Z",
        "message": {"content": [{"type": "tool_use", "id": uid, "name": name, "input": inp}]},
    }


def shell(uid, command):
    return use(uid, "mcp__codescout__run_command", command=command)


class ProbeCase(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = pathlib.Path(tmp.name)

    def transcript(self, folder, session, *records, profile=".claude"):
        d = self.home / profile / "projects" / folder
        d.mkdir(parents=True, exist_ok=True)
        (d / f"{session}.jsonl").write_text("".join(json.dumps(r) + "\n" for r in records))

    def run_probe(self, script):
        out = subprocess.run(
            [sys.executable, "-I", str(SCRIPTS / script), "--since", "2026-01-01", "--until", "2026-01-02"],
            env={**os.environ, "HOME": str(self.home)},
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        tables, name = {}, None
        for line in out.splitlines():
            if line.startswith("== "):
                name = line[3:].split(" ==")[0]
                tables[name] = []
            elif name:
                tables[name].append(line)
        self.assertEqual(tuple(tables), TABLES, out)
        return tables

    def calls(self, table, label):
        rows = [line for line in table if line.startswith(f"{label:16} ")]
        self.assertEqual(len(rows), 1, f"{label!r} in {table}")
        return int(rows[0][16:].split()[0])


class Law1(ProbeCase):
    def probe(self):
        return self.run_probe("probe_law1_field_use.py")

    def shell_calls(self, *commands):
        self.transcript(MAIN, "s", *[shell(f"u{i}", c) for i, c in enumerate(commands)])
        return self.calls(self.probe()["main checkout"], "shell")

    def test_linked_worktree_sessions_get_their_own_table_and_a_total(self):
        self.transcript(MAIN, "a", use("1", "Read", file_path="/r/src/lib.rs"))
        self.transcript(
            WORKTREE,
            "b",
            use("2", "mcp__codescout__read_file", path="src/lib.rs", start_line=1),
            use("3", "mcp__codescout__symbols", path="src/lib.rs"),
            profile=".claude-stef",
        )
        t = self.probe()
        self.assertEqual(self.calls(t["main checkout"], "whole"), 1)
        self.assertEqual(self.calls(t["main checkout"], "range"), 0)
        self.assertEqual(self.calls(t["linked worktrees"], "range"), 1)
        self.assertEqual(self.calls(t["linked worktrees"], "symbols"), 1)
        for route in ("whole", "range", "symbols"):
            self.assertEqual(self.calls(t["main + linked worktrees"], route), 1)

    def test_a_write_is_not_a_read(self):
        self.assertEqual(
            self.shell_calls(
                "cat > src/generated.py <<'EOF'\nimport os\ncat fake.rs\nEOF",
                "cat <<EOF >> src/a.rs\nhead fake.rs\nEOF",
                "sed -i 's/a/b/' src/lib.rs",
                "sed -n -i 1p src/lib.rs",
                "sed -n --in-place 1p src/lib.rs",
                "cat src/a.rs src/b.rs > src/c.rs",
                "head -5 src/a.rs >> notes.txt",
                "cat src/a.rs 1> out.txt",
                "cat src/a.rs &> out.txt",
                "python3 - <<'PY'\ncat fake.rs\nPY",
            ),
            0,
        )

    def test_a_genuine_read_still_counts(self):
        self.assertEqual(
            self.shell_calls(
                "sed -n 1,40p src/lib.rs",
                "cat src/lib.rs",
                "cat src/lib.rs 2>/dev/null",
                "cat src/lib.rs 2>&1",
                "awk '$1 > 5' src/lib.rs",
                "sed -n '/->/p' src/lib.rs",
                'grep -q x <<<"$v"\ncat src/lib.rs',
                "echo $((1<<2))\ncat src/lib.rs",
                "cat <<EOF > n.txt\nbody\nEOF\ncat src/lib.rs",
            ),
            9,
        )

    def test_quotes_comments_and_heredoc_marks_hide_no_read(self):
        self.assertEqual(
            self.shell_calls(
                "sed -n '1,5p;20,30p' src/lib.rs",
                "awk 'NR>5 && NR<9 || NR==1' src/lib.rs",
                "cat > src/__init__.py <<'EOF'\nEOF\ncat src/lib.rs",
                "grep -c '<<EOF' notes.md\ncat src/lib.rs",
                "echo $((x<<y))\ncat src/lib.rs",
                "grep -q x <<<word\ncat src/lib.rs",
                "# don't stop\ncat src/lib.rs # a -> b, it's fine",
                "cat src/lib.rs > /dev/stdout",
                "cat src/lib.rs >&2",
                'cat "src/lib.rs"',
            ),
            10,
        )

    def test_quoted_and_heredoc_text_is_not_a_command(self):
        self.assertEqual(
            self.shell_calls(
                "cat <<'END-OF'\ncat fake.rs\nEND-OF",
                "cat <<-EOF\n\tcat fake.rs\n\tEOF",
                "python3 <<EOF\ncat fake.rs",
                'python3 -c "x\ncat fake.rs"',
                'cat src/a.rs > "out file.txt"',
                "cat src/a.rs >| out.txt",
            ),
            0,
        )

    def test_the_edges_of_the_lexer(self):
        self.assertEqual(
            self.shell_calls(
                'cat src/lib.rs >> /dev/stderr',
                '((y = 1 << n))\ncat src/lib.rs',
                'echo it\\\'s\ncat src/lib.rs',
                'echo "a \\" b"; cat src/lib.rs',
                'cat notes#1 src/lib.rs',
                'cat <<A <<B\ntext\nA\ntext\nB\ncat src/lib.rs',
                "sed -n 1p src/my-index.rs",
            ),
            7,
        )

    def test_edges_that_are_no_read(self):
        self.assertEqual(
            self.shell_calls(
                """awk '{print "write.rs mtime", $6}' notes.log""",
                "tail -1 log; pgrep -f 'cli.ts serve'",
                "cat <<A <<B\nA\ncat fake.rs\nB",
                "cat src/a.rs >|out.txt",
            ),
            0,
        )

    def test_the_sed_row_the_window_and_every_profile_and_worktree(self):
        early = shell("early", "cat src/lib.rs")
        early["timestamp"] = "2025-12-31T12:00:00Z"
        self.transcript(MAIN, "a", early, shell("1", "sed -n 1p src/lib.rs"), shell("2", "cat src/lib.rs"))
        profiles = (".claude", ".claude-kat", ".claude-stef", ".claude-albert", ".claude-sdd", ".claude-codemode")
        for i, profile in enumerate(profiles):
            self.transcript(f"{MAIN}--worktrees-w{i}", "s", shell(f"w{i}", "cat src/lib.rs"), profile=profile)
        t = self.probe()
        self.assertEqual(self.calls(t["main checkout"], "shell"), 2)
        self.assertEqual(self.calls(t["main checkout"], "shell: sed -n"), 1)
        self.assertEqual(self.calls(t["linked worktrees"], "shell"), 6)
        both = [line for line in t["main + linked worktrees"] if line.startswith(f"{'shell':16} ")][0].split()
        self.assertEqual(both[1:4], ["8", "7", "100%"])

    def test_a_replayed_call_counts_once_and_stays_with_the_main_checkout(self):
        record = shell("same", "cat src/lib.rs")
        self.transcript(MAIN, "a", record)
        self.transcript(MAIN, "resumed", record)
        self.transcript(WORKTREE, "moved", record)
        t = self.probe()
        self.assertEqual(self.calls(t["main checkout"], "shell"), 1)
        self.assertEqual(self.calls(t["linked worktrees"], "shell"), 0)
        self.assertEqual(self.calls(t["main + linked worktrees"], "shell"), 1)


class Law45(ProbeCase):
    def probe(self):
        return self.run_probe("probe_law45_field_use.py")

    def test_native_read_and_edit_are_separate_and_worktrees_are_counted(self):
        self.transcript(
            MAIN,
            "a",
            use("1", "Read", file_path="/r/a.md"),
            use("2", "Edit", file_path="/r/a.md"),
            use("3", "Edit", file_path="/r/a.md"),
            use("4", "mcp__codescout__read_file", path="a.md", force=True),
        )
        replay = use("5", "mcp__codescout__read_file", path="b.md")
        self.transcript(
            WORKTREE,
            "b",
            replay,
            use("6", "Read", file_path="/r/b.md"),
            use("7", "mcp__codescout__edit_file", path="b.md", heading="## A"),
        )
        self.transcript(WORKTREE, "c", replay)
        t = self.probe()
        main, linked, both = (t[name] for name in TABLES)
        self.assertEqual(self.calls(main, "native"), 3)
        self.assertEqual(self.calls(main, "native Read"), 1)
        self.assertEqual(self.calls(main, "native Edit"), 2)
        self.assertEqual(self.calls(linked, "read bare"), 1)
        self.assertEqual(self.calls(linked, "edit heading"), 1)
        self.assertEqual(self.calls(both, "native Read"), 2)
        self.assertEqual(self.calls(both, "read force"), 1)
        self.assertIn("native Read / (native Read + read_file): 50.0%", main)
        self.assertIn("native Read / (native Read + read_file): 50.0%", both)
        self.assertIn("native (Read + Edit) / (native + read_file): 75.0%", main)

    def test_a_markdown_call_with_no_route_is_skipped(self):
        self.transcript(MAIN, "a", use("1", "mcp__codescout__symbols", path="a.md"))
        self.assertEqual(self.calls(self.probe()["main checkout"], "native"), 0)

    def test_only_markdown_counts_and_each_route_keeps_its_name(self):
        replay = use("1", "mcp__codescout__read_file", path="a.md", start_line=1)
        early = use("0", "Read", file_path="a.md")
        early["timestamp"] = "2025-12-31T12:00:00Z"
        self.transcript(
            MAIN,
            "a",
            early,
            replay,
            use("2", "mcp__codescout__read_file", path="a.rs", force=True),
            use("3", "mcp__codescout__edit_file", path="a.md", insert="append", new_string="x"),
            use("4", "mcp__codescout__edit_file", path="a.md", old_string="a", new_string="b"),
        )
        self.transcript(WORKTREE, "moved", replay)
        t = self.probe()
        main, linked, both = (t[name] for name in TABLES)
        self.assertEqual(self.calls(main, "read range"), 1)
        self.assertEqual(self.calls(main, "read force"), 0)
        self.assertEqual(self.calls(main, "native"), 0)
        self.assertEqual(self.calls(main, "edit insert"), 1)
        self.assertNotIn("%", [line for line in main if line.startswith("edit insert")][0])
        self.assertIn("markdown reads (read_file): 1; markdown edits (edit_file): 1", main)
        self.assertEqual(self.calls(linked, "read range"), 0)
        self.assertEqual(self.calls(both, "read range"), 1)

    def test_every_profile_counts_and_the_total_adds_the_sessions(self):
        read = "mcp__codescout__read_file"
        self.transcript(MAIN, "a", use("main", read, path="a.md"))
        profiles = (".claude", ".claude-kat", ".claude-stef", ".claude-albert", ".claude-sdd", ".claude-codemode")
        for i, profile in enumerate(profiles):
            self.transcript(WORKTREE, f"s{i}", use(f"w{i}", read, path="a.md"), profile=profile)
        t = self.probe()
        self.assertEqual(self.calls(t["linked worktrees"], "read bare"), 6)
        both = [line for line in t["main + linked worktrees"] if line.startswith(f"{'read bare':16} ")][0].split()
        self.assertEqual(both[2:4], ["7", "7"])


if __name__ == "__main__":
    unittest.main()
