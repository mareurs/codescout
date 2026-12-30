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


def unit(tree, package, digest, new_layout, fingerprint, files=(), run=False, mtime=None, **meta):
    """One unit as Cargo writes it: `fingerprint` is the stem of its JSON file, `files` are its compiled files."""
    if new_layout:
        base = tree / "build" / package / digest
        fp, out = base / "fingerprint", base / "out"
    else:
        fp = tree / ".fingerprint" / f"{package}-{digest}"
        script = "build-script" in fingerprint
        out = tree / "build" / f"{package}-{digest}" if script else tree / "deps"
        if run:
            out = out / "out"
    for d in (fp, out) + ((base / "run",) if new_layout and run else ()):
        d.mkdir(parents=True, exist_ok=True)
    js = fp / f"{fingerprint}.json"
    js.write_text(json.dumps({"features": "[]", "profile": 1, **meta}))
    if mtime is not None:
        os.utime(js, (mtime, mtime))
    for name in files:
        (out / name).write_text("")


def one_build(profile, new_layout, seed):
    """The files of one `cargo test --no-run`, read off trees of cargo 1.99.1 and 1.101.0 (2026-12-30): a build
    script and its run, a library, its unit tests, a binary, a dependency. `seed` starts each hash."""
    h = [seed + str(n) * 15 for n in range(6)]
    unit(profile, "codescout", h[0], new_layout, "build-script-build-script-build",
         ["build_script_build.d" if new_layout else f"build_script_build-{h[0]}.d"])
    unit(profile, "codescout", h[1], new_layout, "run-build-script-build-script-build", ["copied.md", "c.d"], run=True)
    unit(profile, "codescout", h[2], new_layout, "lib-codescout",
         [f"codescout-{h[2]}.d", f"libcodescout-{h[2]}.rlib", f"libcodescout-{h[2]}.rmeta"])
    unit(profile, "codescout", h[3], new_layout, "test-lib-codescout", [f"codescout-{h[3]}", f"codescout-{h[3]}.d"])
    unit(profile, "codescout", h[4], new_layout, "bin-codescout",
         ["codescout", "codescout.d"] if new_layout else [f"codescout-{h[4]}", f"codescout-{h[4]}.d"])
    unit(profile, "codescout-embed", h[5], new_layout, "lib-codescout_embed",
         [f"codescout_embed-{h[5]}.d", f"libcodescout_embed-{h[5]}.rlib"])


class DepsStats(unittest.TestCase):
    ONE = {"deps_files": 9, "fp_dirs": 6, "gens_codescout": 3}

    # mutation: read one layout only, count the files of a build script or of its run, or miss a binary's dep-info.
    def test_the_same_build_gives_the_same_figures_in_both_layouts(self):
        for new_layout in (False, True):
            with self.subTest(new_layout=new_layout), tempfile.TemporaryDirectory() as d:
                one_build(Path(d) / "debug", new_layout, "a")
                self.assertEqual(gpl.deps_stats(d), self.ONE)

    def test_a_tree_with_both_layouts_counts_each_unit_once(self):
        with tempfile.TemporaryDirectory() as d:
            one_build(Path(d) / "debug", False, "a")
            one_build(Path(d) / "debug", True, "b")
            self.assertEqual(gpl.deps_stats(d), {k: 2 * v for k, v in self.ONE.items()})

    def test_a_missing_tree_is_all_zero(self):
        self.assertEqual(gpl.deps_stats("/nonexistent/slot"), {"deps_files": 0, "fp_dirs": 0, "gens_codescout": 0})


class Variants(unittest.TestCase):
    def test_a_unit_built_since_the_lease_names_its_features_and_profile(self):
        for new_layout in (False, True):
            with self.subTest(new_layout=new_layout), tempfile.TemporaryDirectory() as d:
                profile = Path(d)
                unit(profile, "codescout", "a" * 16, new_layout, "lib-codescout", features="[\"default\", \"http\"]",
                     profile=2479888663174618594, rustflags=["-C", "x"])
                unit(profile, "codescout", "b" * 16, new_layout, "lib-codescout", mtime=1000)
                unit(profile, "serde", "c" * 16, new_layout, "lib-serde")
                out = gpl.variant_summary(profile, since=time.time() - 60)
                self.assertRegex(out, r"^a{16}:lib-codescout:features=\[\"default\", \"http\"\]"
                                      r":profile=2479888663174618594:rf=[0-9a-f]{6}$")

    def test_a_tree_with_both_layouts_names_each_unit_once(self):
        with tempfile.TemporaryDirectory() as d:
            one_build(Path(d), False, "a")
            one_build(Path(d), True, "b")
            named = [row.split(":")[0] for row in gpl.variant_summary(Path(d), since=0).split(" | ")]
            self.assertEqual(sorted(named), sorted(s + str(n) * 15 for s in "ab" for n in range(6)))

    def test_an_empty_or_missing_dir_is_an_empty_summary(self):
        self.assertEqual(gpl.variant_summary(Path("/nonexistent/debug"), since=0), "")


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
            # The mark of a unit that the leased command built: its fingerprint is newer than the lease.
            unit(slot / "debug", "codescout", "a" * 16, True, "lib-codescout", mtime=time.time() + 60)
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
            self.assertIn("a" * 16, field(end, "new_variants"))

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
