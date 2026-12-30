#!/usr/bin/env python3
"""Append-only log of the gate pool: what admitted a lease, how each leased slot grew, what built it.

Why it exists (bug 1a6ad4aa9d098477): the RAM pool filled mid-run and nothing recorded which slot grew,
what the admission test believed at lease time, or which command line made a new build variant. The
verdict of `ram_pool_fits` went to one run's stderr and was lost, and the gate printed one summary line
only on a red run.

Two entry points, both best effort: a failure here never changes the exit status of a lease or a gate.

  gate_pool_log.py event NAME key=value ...   append one line (the shell glue in slot-pool.sh uses this)
  gate_pool_log.py watch --pid P --pool DIR --tier ram|disk --slot-dir DIR --who NAME [--interval S]
                                              follow one lease until process P ends, sampling its slot

`watch` is started detached beside the lease. It closes every inherited descriptor first, because the
lease lock sits on an fd that children inherit and a watcher that kept it would pin the slot for as long
as it runs (bug-fix-session-log:F-173). It ends when the leader process is gone or a zombie, and never
takes a lock itself: held slots are read from /proc/locks.

The log is one line per event, `key=value` pairs, values with a space, quote or `=` JSON-quoted. A line is
cut under 3400 bytes so one O_APPEND write stays atomic. The log is not rotated: it grows by about two lines a
minute for each running lease (one `sample` every 30 s), plus one `evict_scan` every 10 minutes and one per evictor run under memory pressure, so empty it
with `: > file` when it is not needed. The file is
`$XDG_STATE_HOME/codescout/gate-pool.log` (else `~/.local/state/...`); CODESCOUT_GATE_POOL_LOG names another
file, or `off` for none.
"""
import argparse
import hashlib
import heapq
import json
import os
from pathlib import Path
import re
import signal
import sys
import time

MIB = 1024 * 1024
LINE_CAP = 3400
VALUE_CAP = 1200
SLOT_RE = re.compile(r"^slot-(\d+)$")
HASH_RE = re.compile(r"^[0-9a-f]{16}$")
WORKSPACE_PACKAGES = ("codescout", "codescout-embed")
UNIT_RE = re.compile(r"^(?:%s)-([0-9a-f]{16})$" % "|".join(WORKSPACE_PACKAGES))
GEN_RE = re.compile(r"^(?:lib)?codescout-([0-9a-f]{16})\.d$")
# Cargo 1.101 names the dep-info of a binary without the hash; its unit directory holds it.
UNIT_GEN_RE = re.compile(r"^(?:lib)?codescout(?:-[0-9a-f]{16})?\.d$")
LEASE_ENV_KNOBS = ("CARGO_PROFILE_DEV_DEBUG", "CARGO_INCREMENTAL", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS",
                   "RUSTC_WRAPPER", "CARGO_BUILD_JOBS", "CARGO_TARGET_DIR", "RUSTUP_TOOLCHAIN")


def log_path(env=None):
    env = os.environ if env is None else env
    named = env.get("CODESCOUT_GATE_POOL_LOG", "")
    if named:
        return None if named == "off" else Path(named)
    state = env.get("XDG_STATE_HOME", "")
    if state and os.path.isabs(state):
        base = Path(state)
    else:
        home = env.get("HOME")
        if not home:
            return None
        base = Path(home) / ".local" / "state"
    return base / "codescout" / "gate-pool.log"


def _quote(value):
    value = str(value)
    if len(value) > VALUE_CAP:
        value = value[:VALUE_CAP - 1] + "…"
    if value == "" or any(c in value for c in ' "=\\') or any(ord(c) < 32 for c in value):
        return json.dumps(value, ensure_ascii=False)
    return value


def format_line(event, fields, now=None):
    now = time.time() if now is None else now
    ts = time.strftime("%Y-%m-%dT%H:%M:%S%z", time.localtime(now))
    parts = [f"ts={ts}", f"event={_quote(event)}"] + [f"{k}={_quote(v)}" for k, v in fields]
    line = " ".join(parts)
    raw = line.encode()
    if len(raw) > LINE_CAP:
        line = raw[:LINE_CAP - 3].decode(errors="ignore") + "…"
    return line


def split_fields(line):
    """The (key, value) pairs of one log line, in order. Inverse of format_line."""
    out, i, n = [], 0, len(line)
    decoder = json.JSONDecoder()
    while i < n:
        while i < n and line[i] == " ":
            i += 1
        eq = line.find("=", i)
        if eq < 0:
            break
        key = line[i:eq]
        i = eq + 1
        if i < n and line[i] == '"':
            try:
                value, end = decoder.raw_decode(line, i)
            except ValueError:
                value, end = line[i:], n
            i = end
        else:
            j = line.find(" ", i)
            j = n if j < 0 else j
            value, i = line[i:j], j
        out.append((key, value))
    return out


def append(event, fields=None, env=None, now=None):
    """Append one line. True when written; False when logging is off or the write failed. Never raises."""
    path = log_path(env)
    if path is None:
        return False
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        data = (format_line(event, list(fields or []), now) + "\n").encode()
        fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
        try:
            os.write(fd, data)
        finally:
            os.close(fd)
        return True
    except OSError:
        return False


def tree_mb(path):
    """Disk use of a tree in whole MiB (floor), hard links counted once like du, symlinks not followed."""
    total, seen = 0, set()
    stack = [str(path)]
    while stack:
        cur = stack.pop()
        try:
            st = os.lstat(cur)
        except OSError:
            continue
        if st.st_nlink > 1 and not os.path.isdir(cur) and not os.path.islink(cur):
            key = (st.st_dev, st.st_ino)
            if key in seen:
                continue
            seen.add(key)
        total += st.st_blocks * 512
        if os.path.isdir(cur) and not os.path.islink(cur):
            try:
                with os.scandir(cur) as it:
                    stack.extend(e.path for e in it)
            except OSError:
                continue
    return total // MIB


def locked_inodes(text):
    """The (major, minor, inode) of every file under an flock(2) lock, from /proc/locks text."""
    held = set()
    for line in text.splitlines():
        tok = line.split()
        if len(tok) < 6 or tok[1] != "FLOCK":
            continue
        try:
            maj, minor, ino = tok[5].split(":")
            held.add((int(maj, 16), int(minor, 16), int(ino)))
        except ValueError:
            continue
    return held


def read_locks():
    try:
        return locked_inodes(Path("/proc/locks").read_text())
    except OSError:
        return set()


def slot_table(pool, held, now=None):
    now = time.time() if now is None else now
    rows = []
    try:
        entries = list(os.scandir(pool))
    except OSError:
        return rows
    for entry in entries:
        m = SLOT_RE.match(entry.name)
        if not m or not entry.is_dir(follow_symlinks=False):
            continue
        n = int(m.group(1))
        is_held, lessee, age = False, "", None
        try:
            st = os.stat(Path(pool) / f"slot-{n}.lock")
            is_held = (os.major(st.st_dev), os.minor(st.st_dev), st.st_ino) in held
        except OSError:
            pass
        stamp = Path(entry.path) / ".codescout-lessee"
        try:
            lessee = stamp.read_text().splitlines()[0].strip() if stamp.stat().st_size else ""
            age = int((now - stamp.stat().st_mtime) // 60)
        except (OSError, IndexError):
            pass
        rows.append({"slot": n, "mb": tree_mb(entry.path), "held": is_held, "lessee": lessee, "stamp_age_min": age})
    return sorted(rows, key=lambda r: r["slot"])


def slots_text(table):
    return ",".join(f"{r['slot']}:{r['mb']}:{'held' if r['held'] else 'idle'}" for r in table)


def device_figures(path, mm_stat_path=None):
    out = {}
    try:
        sv = os.statvfs(path)
        out["total_mb"] = sv.f_blocks * sv.f_frsize // MIB
        out["used_mb"] = (sv.f_blocks - sv.f_bfree) * sv.f_frsize // MIB
        out["free_mb"] = sv.f_bavail * sv.f_frsize // MIB
        if mm_stat_path is None:
            st = os.stat(path)
            mm_stat_path = Path(f"/sys/dev/block/{os.major(st.st_dev)}:{os.minor(st.st_dev)}/mm_stat")
    except OSError:
        pass
    try:
        f = Path(mm_stat_path).read_text().split()
        out["orig_mb"], out["ram_used_mb"], out["ram_cap_mb"] = int(f[0]) // MIB, int(f[2]) // MIB, int(f[3]) // MIB
    except (OSError, ValueError, IndexError, TypeError):
        pass
    return out


def _subdirs(path):
    """The directories in `path`, links left out, by name; none when it cannot be read."""
    try:
        with os.scandir(path) as entries:
            return sorted((e for e in entries if e.is_dir(follow_symlinks=False)), key=lambda e: e.name)
    except OSError:
        return []


def build_units(profile):
    """The units of the layout of Cargo 1.101 and later, `build/<package>/<hash>/`, as (package, hash, path).

    Cargo before 1.101 keeps `build/<package>-<hash>/` for a build script. A name in there is `out` or a file, never a
    hash with a `fingerprint/`, so a tree that holds both layouts gives each unit once.
    """
    for package in _subdirs(Path(profile) / "build"):
        for unit in _subdirs(package.path):
            if HASH_RE.match(unit.name) and os.path.isdir(os.path.join(unit.path, "fingerprint")):
                yield package.name, unit.name, Path(unit.path)


def variant_summary(profile, since):
    """The workspace units of the profile directory whose fingerprint was written since `since`: hash, unit,
    features, profile hash. It reads both layouts of Cargo: `.fingerprint/` and `build_units`."""
    dirs = [(UNIT_RE.match(e.name).group(1), Path(e.path)) for e in _subdirs(Path(profile) / ".fingerprint")
            if UNIT_RE.match(e.name)]
    dirs += [(unit, path / "fingerprint") for package, unit, path in build_units(profile)
             if package in WORKSPACE_PACKAGES]
    rows = []
    for unit, fp in dirs:
        for js in sorted(fp.glob("*.json")):
            try:
                if js.stat().st_mtime < since:
                    continue
                j = json.loads(js.read_text())
            except (OSError, ValueError):
                continue
            rf = hashlib.sha1(json.dumps(j.get("rustflags"), sort_keys=True).encode()).hexdigest()[:6]
            rows.append(f"{unit}:{js.stem}:features={j.get('features')}"
                        f":profile={j.get('profile')}:rf={rf}")
    if len(rows) > 12:
        rows = rows[:12] + [f"+{len(rows) - 12} more"]
    return " | ".join(rows)


def _proc_fields(pid):
    try:
        raw = Path(f"/proc/{pid}/stat").read_text()
    except OSError:
        return None
    return raw[raw.rfind(")") + 2:].split()


def proc_start(pid):
    f = _proc_fields(pid)
    return f[19] if f and len(f) > 19 else None


def is_alive(pid, start):
    f = _proc_fields(pid)
    return bool(f) and f[0] != "Z" and (start is None or (len(f) > 19 and f[19] == start))


def proc_cmdline(pid):
    try:
        return Path(f"/proc/{pid}/cmdline").read_bytes().replace(b"\0", b" ").decode(errors="replace").strip()
    except OSError:
        return ""


def proc_environ(pid):
    try:
        raw = Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
    except OSError:
        return {}
    out = {}
    for item in raw:
        k, _, v = item.decode(errors="replace").partition("=")
        out[k] = v
    return out


def deps_stats(slot_dir):
    """Compiled files, fingerprint units, and the distinct build hashes of the `codescout` crate.

    Cargo before 1.101 keeps them in `deps/` and `.fingerprint/`, later ones in `build_units`; a slot holds both after
    the toolchain moves, and the figures are their sum. The files of a build script and of its run (its `out/` is the
    OUT_DIR) are not counted, because `deps/` never held them.
    """
    profile = Path(slot_dir) / "debug"
    files, fps, gens = 0, 0, set()
    try:
        for e in os.scandir(profile / "deps"):
            files += 1
            m = GEN_RE.match(e.name)
            if m:
                gens.add(m.group(1))
    except OSError:
        pass
    try:
        fps = sum(1 for _ in os.scandir(profile / ".fingerprint"))
    except OSError:
        pass
    for package, unit, path in build_units(profile):
        fps += 1
        if (path / "run").is_dir():
            continue
        try:
            names = [n for n in os.listdir(path / "out") if not n.startswith("build_script_")]
        except OSError:
            continue
        files += len(names)
        if package == "codescout" and any(UNIT_GEN_RE.match(n) for n in names):
            gens.add(unit)
    return {"deps_files": files, "fp_dirs": fps, "gens_codescout": len(gens)}


def top_files(slot_dir, count=15):
    heap = []
    for root, _dirs, names in os.walk(slot_dir):
        for name in names:
            p = os.path.join(root, name)
            try:
                st = os.lstat(p)
            except OSError:
                continue
            heapq.heappush(heap, (st.st_size, os.path.relpath(p, slot_dir)))
            if len(heap) > count:
                heapq.heappop(heap)
    return ",".join(f"{size // MIB}:{rel}" for size, rel in sorted(heap, reverse=True))


def _slot_number(slot_dir):
    m = SLOT_RE.match(Path(slot_dir).name)
    return m.group(1) if m else ""


def watch(pid, pool, tier, slot_dir, who, interval=30.0, poll=1.0, env=None, low_free_mb=2048,
          now=time.time, sleep=time.sleep):
    slot_dir, pool = Path(slot_dir), Path(pool)
    start_id = proc_start(pid)
    t0 = now()
    base = [("who", who), ("tier", tier), ("slot", _slot_number(slot_dir)), ("pid", pid)]

    def measure():
        table = slot_table(pool, read_locks()) if tier == "ram" else []
        own = next((r["mb"] for r in table if str(r["slot"]) == _slot_number(slot_dir)), None)
        return table, tree_mb(slot_dir) if own is None else own

    table, own0 = measure()
    dev0 = device_figures(pool)
    stats0 = deps_stats(slot_dir)
    environ = proc_environ(pid)
    knobs = [(k, environ[k]) for k in LEASE_ENV_KNOBS if k in environ]
    try:
        cwd = os.readlink(f"/proc/{pid}/cwd")
    except OSError:
        cwd = ""
    append("lease", base + [("checkout", cwd), ("own_mb", own0)] + list(stats0.items()) + list(dev0.items())
           + ([("slots", slots_text(table))] if table else []) + knobs, env=env)

    peak_own, own_prev, peak_used = own0, own0, dev0.get("used_mb", 0)
    min_free = dev0.get("free_mb")
    low_fired, last_cmd = False, ""
    next_sample = t0 + min(interval, 2.0)
    while True:
        sleep(poll)
        if not is_alive(pid, start_id):
            break
        t = now()
        if t < next_sample:
            continue
        next_sample = t + interval
        table, own = measure()
        dev = device_figures(pool)
        stats = deps_stats(slot_dir)
        peak_own, peak_used = max(peak_own, own), max(peak_used, dev.get("used_mb", 0))
        if dev.get("free_mb") is not None:
            min_free = dev["free_mb"] if min_free is None else min(min_free, dev["free_mb"])
        cmd = proc_cmdline(pid)
        extra = [("cmd", cmd)] if cmd and cmd != last_cmd else []
        last_cmd = cmd or last_cmd
        try:
            load1 = os.getloadavg()[0]
        except OSError:
            load1 = ""
        append("sample", base + [("own_mb", own), ("own_delta_mb", own - own_prev)] + list(stats.items())
               + list(dev.items()) + ([("slots", slots_text(table))] if table else []) + [("load1", load1)] + extra,
               env=env)
        own_prev = own
        if not low_fired and dev.get("free_mb") is not None and dev["free_mb"] < low_free_mb:
            low_fired = True
            append("low_free", base + [("free_mb", dev["free_mb"]), ("own_mb", own), ("top_files", top_files(slot_dir))]
                   + ([("slots", slots_text(table))] if table else []) + extra, env=env)
    table, own_end = measure()
    dev_end = device_figures(pool)
    stats_end = deps_stats(slot_dir)
    peak_own = max(peak_own, own_end)
    append("end", base + [("duration_s", int(now() - t0)), ("own_start_mb", own0), ("own_end_mb", own_end),
                          ("peak_own_mb", peak_own), ("growth_mb", own_end - own0), ("peak_used_mb", peak_used)]
           + ([("min_free_mb", min_free)] if min_free is not None else [])
           + [("free_mb_end", dev_end.get("free_mb", ""))]
           + [(f"{k}_start", v) for k, v in stats0.items()] + [(f"{k}_end", v) for k, v in stats_end.items()]
           + ([("slots", slots_text(table))] if table else [])
           + [("new_variants", variant_summary(slot_dir / "debug", since=t0))], env=env)
    return 0


def _event_cli(args):
    if not args:
        return 0
    fields = []
    for item in args[1:]:
        k, sep, v = item.partition("=")
        if sep and k:
            fields.append((k, v))
    append(args[0], fields)
    return 0


def _watch_cli(args):
    ap = argparse.ArgumentParser(prog="gate_pool_log.py watch")
    ap.add_argument("--pid", type=int, required=True)
    ap.add_argument("--pool", required=True)
    ap.add_argument("--tier", choices=("ram", "disk"), required=True)
    ap.add_argument("--slot-dir", required=True)
    ap.add_argument("--who", default="")
    ap.add_argument("--interval", type=float, default=30.0)
    ns = ap.parse_args(args)
    # Every inherited descriptor goes first: one of them may be the lease's lock (see the module doc).
    os.closerange(3, 4096)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    try:
        return watch(ns.pid, ns.pool, ns.tier, ns.slot_dir, ns.who, interval=ns.interval)
    except Exception as exc:  # a detached helper must not die loudly
        append("watch_error", [("who", ns.who), ("error", repr(exc))])
        return 0


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        if argv and argv[0] == "event":
            return _event_cli(argv[1:])
        if argv and argv[0] == "watch":
            return _watch_cli(argv[1:])
    except SystemExit:
        raise
    except Exception:
        return 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
