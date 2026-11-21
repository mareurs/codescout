"""The gate pool log: one line per lease decision, sample and end, so a full RAM pool can be explained.

Behavioral acceptance for scripts/gate_pool_log.py (bug 1a6ad4aa9d098477: the pool filled mid-run and
nothing recorded which slot grew, what admitted it, or which command made a new build variant).

Run it with `python3 -m pytest tests/test_gate_pool_log.py`. The watcher cases start real child processes and
take a few seconds. The shell half (the watcher beside a real lease) is case Y of tests/gate-slot.sh.
"""
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
sys.path.insert(0, str(SCRIPTS))
import gate_pool_log as gpl  # noqa: E402

MIB = 1024 * 1024


def write_mb(path, mb):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(os.urandom(1024) * (mb * 1024))


def lines(path):
    return [ln for ln in Path(path).read_text().splitlines() if ln]


def field(line, key):
    for part in gpl.split_fields(line):
        if part[0] == key:
            return part[1]
    return None


class LogPath(unittest.TestCase):
    def test_default_is_under_an_absolute_xdg_state_home(self):
        p = gpl.log_path({"XDG_STATE_HOME": "/s/state", "HOME": "/h"})
        self.assertEqual(p, Path("/s/state/codescout/gate-pool.log"))

    def test_a_relative_xdg_state_home_falls_back_to_home(self):
        p = gpl.log_path({"XDG_STATE_HOME": "rel", "HOME": "/h"})
        self.assertEqual(p, Path("/h/.local/state/codescout/gate-pool.log"))

    def test_off_disables_and_a_path_overrides(self):
        self.assertIsNone(gpl.log_path({"CODESCOUT_GATE_POOL_LOG": "off", "HOME": "/h"}))
        self.assertEqual(gpl.log_path({"CODESCOUT_GATE_POOL_LOG": "/x/y.log", "HOME": "/h"}), Path("/x/y.log"))

    def test_no_home_and_no_override_means_no_log(self):
        self.assertIsNone(gpl.log_path({}))


class Line(unittest.TestCase):
    def test_fields_keep_their_order_and_a_space_is_quoted(self):
        s = gpl.format_line("admit", [("who", "gate.sh"), ("reason", "pool is full")], now=0)
        self.assertTrue(s.startswith("ts="), s)
        self.assertIn("event=admit who=gate.sh reason=\"pool is full\"", s)

    def test_quotes_and_newlines_cannot_break_the_line(self):
        s = gpl.format_line("x", [("v", 'a"b\nc')], now=0)
        self.assertNotIn("\n", s)
        self.assertEqual(dict(gpl.split_fields(s))["v"], 'a"b\nc')

    def test_a_long_value_is_cut_so_one_write_stays_atomic(self):
        s = gpl.format_line("x", [("v", "a" * 10000)], now=0)
        self.assertLess(len(s.encode()), 3500)
        self.assertTrue(dict(gpl.split_fields(s))["v"].endswith("…"))


class Append(unittest.TestCase):
    def test_two_events_make_two_lines_and_the_parent_is_created(self):
        with tempfile.TemporaryDirectory() as d:
            env = {"CODESCOUT_GATE_POOL_LOG": f"{d}/a/b/pool.log"}
            self.assertTrue(gpl.append("one", [("k", "1")], env=env))
            self.assertTrue(gpl.append("two", [("k", "2")], env=env))
            got = lines(f"{d}/a/b/pool.log")
            self.assertEqual([field(g, "event") for g in got], ["one", "two"])

    def test_an_unwritable_log_returns_false_and_never_raises(self):
        with tempfile.TemporaryDirectory() as d:
            Path(d, "file").write_text("x")
            env = {"CODESCOUT_GATE_POOL_LOG": f"{d}/file/sub/pool.log"}
            self.assertFalse(gpl.append("one", [], env=env))

    def test_off_writes_nothing(self):
        self.assertFalse(gpl.append("one", [], env={"CODESCOUT_GATE_POOL_LOG": "off"}))


class TreeSize(unittest.TestCase):
    def test_size_in_mib(self):
        with tempfile.TemporaryDirectory() as d:
            write_mb(Path(d, "a.bin"), 3)
            self.assertEqual(gpl.tree_mb(Path(d)), 3)

    def test_a_hardlink_is_counted_once_like_du(self):
        with tempfile.TemporaryDirectory() as d:
            write_mb(Path(d, "a.bin"), 3)
            os.link(Path(d, "a.bin"), Path(d, "b.bin"))
            self.assertEqual(gpl.tree_mb(Path(d)), 3)

    def test_a_symlink_is_not_followed(self):
        with tempfile.TemporaryDirectory() as d, tempfile.TemporaryDirectory() as other:
            write_mb(Path(other, "big.bin"), 5)
            os.symlink(other, Path(d, "link"))
            self.assertLess(gpl.tree_mb(Path(d)), 1)

    def test_a_missing_tree_is_zero(self):
        self.assertEqual(gpl.tree_mb(Path("/nonexistent/gate-pool-log")), 0)


class Locks(unittest.TestCase):
    SAMPLE = (
        "1: POSIX  ADVISORY  WRITE 11 08:01:777 0 EOF\n"
        "2: FLOCK  ADVISORY  WRITE 1234 00:2f:99 0 EOF\n"
        "3: OFDLCK ADVISORY  READ  55 00:2f:100 0 EOF\n"
        "4: FLOCK  ADVISORY  READ  1300 00:2f:101 0 EOF\n"
        "garbage\n"
    )

    def test_only_flock_entries_count_and_the_inode_is_decimal(self):
        self.assertEqual(gpl.locked_inodes(self.SAMPLE), {(0x00, 0x2F, 99), (0x00, 0x2F, 101)})

    def test_a_slot_is_held_when_its_lock_file_is_in_the_set(self):
        with tempfile.TemporaryDirectory() as pool:
            pool = Path(pool)
            write_mb(pool / "slot-0" / "debug" / "x.bin", 2)
            (pool / "slot-0" / ".codescout-lessee").write_text("/work/co-a\n")
            (pool / "slot-1").mkdir()
            (pool / "slot-0.lock").write_text("")
            (pool / "slot-1.lock").write_text("")
            (pool / "notes").mkdir()
            st = (pool / "slot-0.lock").stat()
            held = {(os.major(st.st_dev), os.minor(st.st_dev), st.st_ino)}
            table = gpl.slot_table(pool, held)
            self.assertEqual([r["slot"] for r in table], [0, 1])
            self.assertEqual(table[0]["mb"], 2)
            self.assertTrue(table[0]["held"])
            self.assertFalse(table[1]["held"])
            self.assertEqual(table[0]["lessee"], "/work/co-a")


class Device(unittest.TestCase):
    def test_mm_stat_gives_logical_ram_and_cap_in_mib(self):
        with tempfile.TemporaryDirectory() as d:
            mm = Path(d, "mm_stat")
            mm.write_text("29406707712 9128299029 9353719808 21474836480 14806175744 64985 13988131 72234 3569672\n")
            f = gpl.device_figures(Path(d), mm_stat_path=mm)
            self.assertEqual(f["orig_mb"], 29406707712 // MIB)
            self.assertEqual(f["ram_used_mb"], 9353719808 // MIB)
            self.assertEqual(f["ram_cap_mb"], 21474836480 // MIB)
            self.assertIn("free_mb", f)

    def test_without_mm_stat_the_ram_fields_are_absent(self):
        with tempfile.TemporaryDirectory() as d:
            f = gpl.device_figures(Path(d), mm_stat_path=Path(d, "nothing"))
            self.assertNotIn("ram_used_mb", f)
            self.assertIn("free_mb", f)


class Variants(unittest.TestCase):
    def test_a_unit_built_since_the_lease_names_its_features_and_profile(self):
        with tempfile.TemporaryDirectory() as d:
            fp = Path(d)
            new = fp / "codescout-aaaaaaaaaaaaaaaa"
            new.mkdir()
            (new / "lib-codescout.json").write_text(json.dumps(
                {"features": "[\"default\", \"http\"]", "profile": 2479888663174618594, "rustflags": ["-C", "x"]}))
            old = fp / "codescout-bbbbbbbbbbbbbbbb"
            old.mkdir()
            (old / "lib-codescout.json").write_text(json.dumps({"features": "[]", "profile": 1}))
            os.utime(old, (1000, 1000))
            os.utime(old / "lib-codescout.json", (1000, 1000))
            out = gpl.variant_summary(fp, since=time.time() - 60)
            self.assertIn("aaaaaaaaaaaaaaaa", out)
            self.assertIn("default", out)
            self.assertIn("2479888663174618594", out)
            self.assertNotIn("bbbbbbbbbbbbbbbb", out)

    def test_an_empty_or_missing_dir_is_an_empty_summary(self):
        self.assertEqual(gpl.variant_summary(Path("/nonexistent/fp"), since=0), "")


def sleeper(seconds):
    return subprocess.Popen([sys.executable, "-c", f"import time; time.sleep({seconds})"])


class Watch(unittest.TestCase):
    def run_watch(self, child, pool, slot, env, **kw):
        return gpl.watch(pid=child.pid, pool=pool, tier="ram", slot_dir=slot, who="t",
                         interval=0.2, poll=0.05, env=env, **kw)

    def make_pool(self, d):
        pool = Path(d, "pool")
        write_mb(pool / "slot-0" / "debug" / "deps" / "x.bin", 2)
        (pool / "slot-0.lock").write_text("")
        return pool, pool / "slot-0"

    def test_lease_then_samples_then_end_in_that_order(self):
        with tempfile.TemporaryDirectory() as d:
            pool, slot = self.make_pool(d)
            log = f"{d}/pool.log"
            child = sleeper(1.2)
            self.assertEqual(self.run_watch(child, pool, slot, {"CODESCOUT_GATE_POOL_LOG": log}), 0)
            child.wait()
            events = [field(g, "event") for g in lines(log)]
            self.assertEqual(events[0], "lease")
            self.assertEqual(events[-1], "end")
            self.assertIn("sample", events)
            first = lines(log)[0]
            self.assertEqual((field(first, "who"), field(first, "slot"), field(first, "tier")), ("t", "0", "ram"))
            end = lines(log)[-1]
            self.assertIn("peak_own_mb", dict(gpl.split_fields(end)))
            self.assertIn("duration_s", dict(gpl.split_fields(end)))

    def test_a_zombie_leader_counts_as_gone(self):
        with tempfile.TemporaryDirectory() as d:
            pool, slot = self.make_pool(d)
            log = f"{d}/pool.log"
            child = sleeper(0.3)
            time.sleep(0.8)  # exited and NOT reaped: kill(pid, 0) still succeeds, /proc state is Z
            t0 = time.time()
            self.run_watch(child, pool, slot, {"CODESCOUT_GATE_POOL_LOG": log})
            self.assertLess(time.time() - t0, 3)
            child.wait()
            self.assertEqual(field(lines(log)[-1], "event"), "end")

    def test_the_command_line_of_the_leader_is_recorded(self):
        with tempfile.TemporaryDirectory() as d:
            pool, slot = self.make_pool(d)
            log = f"{d}/pool.log"
            child = sleeper(1.0)
            self.run_watch(child, pool, slot, {"CODESCOUT_GATE_POOL_LOG": log})
            child.wait()
            sample = next(g for g in lines(log) if field(g, "event") == "sample")
            self.assertIn("time.sleep", field(sample, "cmd") or "")

    def test_low_free_dumps_the_biggest_files_once(self):
        with tempfile.TemporaryDirectory() as d:
            pool, slot = self.make_pool(d)
            write_mb(slot / "debug" / "deps" / "huge-0123456789abcdef", 4)
            log = f"{d}/pool.log"
            child = sleeper(1.0)
            self.run_watch(child, pool, slot, {"CODESCOUT_GATE_POOL_LOG": log}, low_free_mb=10 ** 9)
            child.wait()
            low = [g for g in lines(log) if field(g, "event") == "low_free"]
            self.assertEqual(len(low), 1)
            self.assertIn("huge-0123456789abcdef", field(low[0], "top_files"))

    def test_the_watcher_does_not_hold_the_slot_lock_it_was_started_beside(self):
        """bug-fix-session-log:F-173: a daemon started mid-run that inherits the lock fd pins the slot."""
        with tempfile.TemporaryDirectory() as d:
            pool, slot = self.make_pool(d)
            lock = pool / "slot-0.lock"
            fd = os.open(lock, os.O_WRONLY)
            fcntl.flock(fd, fcntl.LOCK_EX)
            os.set_inheritable(fd, True)
            leader = sleeper(30)
            env = dict(os.environ, CODESCOUT_GATE_POOL_LOG=f"{d}/pool.log")
            watcher = subprocess.Popen(
                [sys.executable, "-I", str(SCRIPTS / "gate_pool_log.py"), "watch", "--pid", str(leader.pid),
                 "--pool", str(pool), "--tier", "ram", "--slot-dir", str(slot), "--who", "t", "--interval", "5"],
                pass_fds=[fd], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                time.sleep(0.6)  # the watcher has started and closed what it inherited
                os.close(fd)  # the lease holder lets go; only a leaked copy could still hold the lock
                probe = os.open(lock, os.O_WRONLY)
                try:
                    fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    self.fail("the watcher holds the slot lock")
                finally:
                    os.close(probe)
                self.assertIsNone(watcher.poll(), "the watcher must still be running while the leader lives")
            finally:
                leader.kill()
                leader.wait()
                try:
                    watcher.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    watcher.kill()
                    self.fail("the watcher did not stop after its leader died")


class Cli(unittest.TestCase):
    def test_event_appends_a_line_and_splits_on_the_first_equals(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, CODESCOUT_GATE_POOL_LOG=f"{d}/pool.log")
            r = subprocess.run([sys.executable, "-I", str(SCRIPTS / "gate_pool_log.py"), "event", "admit",
                                "who=gate.sh", "reason=a=b c", "free_mb=5"], env=env, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(r.stdout + r.stderr, "")
            got = lines(f"{d}/pool.log")
            self.assertEqual(len(got), 1)
            self.assertEqual(field(got[0], "reason"), "a=b c")
            self.assertEqual(field(got[0], "free_mb"), "5")

    def test_a_bad_argument_never_fails_the_caller(self):
        env = dict(os.environ, CODESCOUT_GATE_POOL_LOG="off")
        r = subprocess.run([sys.executable, "-I", str(SCRIPTS / "gate_pool_log.py"), "event"], env=env,
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0)


if __name__ == "__main__":
    unittest.main()
