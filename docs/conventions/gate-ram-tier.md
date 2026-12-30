---
kind: convention
status: active
title: Gate RAM tier — how to set it up on one machine
owners: []
tags:
  - testing
  - ci
  - gate
  - shared-target
  - zram
---

# Gate RAM tier — how to set it up on one machine

The RAM tier is an opt-in pool of build trees on a zram filesystem. `scripts/gate.sh` and `scripts/with-slot.sh` try it before the disk pool. Design and measurements: [`docs/superpowers/specs/2026-10-31-gate-ram-tier-design.md`](../superpowers/specs/2026-10-31-gate-ram-tier-design.md). Code: `scripts/slot-pool.sh` and `scripts/gate-ram-evict.sh`.

**None of it is installed by the repo.** The repo holds the scripts and this document. The zram drop-in, the pool unit, the config file and the timer exist only on a machine where an operator creates them. The operator runs every root step by hand. No RAM-tier script runs `sudo`, writes to `/etc`, or touches the zram device.

A machine behaves as it did before the tier existed, and prints nothing about it, when two conditions hold. No `gate-pool.env` file exists, and `CODESCOUT_GATE_RAM_POOL` is not set in the environment. A malformed `CODESCOUT_GATE_RAM_` line in an existing file is reported even when no pool is named.

The examples below use `<user>`, `<group>` and `<checkout>`. Replace them.

## 1. The zram device (as root)

Create `/etc/systemd/zram-generator.conf.d/codescout-gate.conf`:

```ini
[zram1]
compression-algorithm = zstd
# `ram` is the memory of the machine. The logical size fills (ENOSPC) before the RAM cap while the ratio is above 2.25;
# the worst measured one is 2.29 (one incremental `--lib` slot).
zram-size = ram * 3 / 4
zram-resident-limit = ram / 3
fs-type = ext4
mount-point = /var/cache/codescout-gate-ram
options = discard,noatime
```

`zram0` stays the swap device. `zram1` is the gate device.

The gate needs these settings:

- `zram-resident-limit` must be above 0. The gate refuses a zram device with no RAM cap, because it cannot check a budget against no cap.
- `options` must include `discard`. Without it, a deleted file never frees its zram RAM. The pool then looks full to the RAM budget, and the budget keeps refusing leases.
- A freed block can reach `mm_stat` only after the next journal commit. Run `sync`, then read `mm_stat` again, before you decide that discard does not work.

The contents of the device are lost at every unmount and reboot. The next lease builds cold.

## 2. The pool directory (as root)

The root directory of the new filesystem belongs to root. A oneshot unit must make the pool directory for your user after each mount. It must also set the ext4 root reserve to 0. By default ext4 reserves 5% for root, and `df` hides that reserve from your user.

Create `/etc/systemd/system/codescout-gate-ram-pool.service`:

```ini
[Unit]
Description=Pool directory for the codescout gate RAM tier
RequiresMountsFor=/var/cache/codescout-gate-ram
Requires=var-cache-codescout\x2dgate\x2dram.mount
After=var-cache-codescout\x2dgate\x2dram.mount

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/tune2fs -m 0 /dev/zram1
ExecStart=/usr/bin/install -d -o <user> -g <group> /var/cache/codescout-gate-ram/pool

[Install]
WantedBy=multi-user.target var-cache-codescout\x2dgate\x2dram.mount
```

`var-cache-codescout\x2dgate\x2dram.mount` is the output of `systemd-escape -p --suffix=mount /var/cache/codescout-gate-ram`.

Two `WantedBy=` targets give two triggers. `multi-user.target` starts the unit at boot. The mount unit starts it each time the mount returns. `Requires=` stops this unit when the mount stops. Without the second trigger, nothing would start the unit again after a remount.

This behaviour is reasoned from systemd semantics. It is not measured. Go-live check 5 tests it.

Then run these commands as root:

```
systemctl daemon-reload
systemctl enable codescout-gate-ram-pool.service
systemctl start codescout-gate-ram-pool.service
```

The `start` makes the pool directory now. Without it, the directory exists only after the next boot or the next mount.

## 3. The config file (as your user)

Create `${XDG_CONFIG_HOME:-$HOME/.config}/codescout/gate-pool.env`. One line is enough:

```
CODESCOUT_GATE_RAM_POOL=/var/cache/codescout-gate-ram/pool
```

Three defaults are a share of the memory of the machine (`MemTotal`), so the same file works on another machine. A value in the file wins over the default:

| Key | Default | 125 GiB | 62 GiB ("64 GB") | 30 GiB ("32 GB") |
|---|---|---|---|---|
| `CODESCOUT_GATE_RAM_SLOTS` | one slot per 7 GiB of a third of the memory, 0 under 40 GiB | 6 | 3 | 0 |
| `CODESCOUT_GATE_RAM_INCR_SLOTS` | the slots less 2, at least 1 | 4 | 1 | 1 (no slot to use it) |
| `CODESCOUT_GATE_RAM_MEM_FLOOR_MB` | a tenth of the memory, at least 6144 | 12800 | 6348 | 6144 |

Only the 125 GiB machine was measured. The other two columns are computed from the same shares, so check them on the machine (section 6). When `MemTotal` cannot be read, the defaults are 2, 1 and 12288.

The other keys have fixed defaults:

```
CODESCOUT_GATE_RAM_GROWTH_MB=4096
CODESCOUT_GATE_RAM_COLD_MB=10240
CODESCOUT_GATE_RAM_IDLE_MIN=60
CODESCOUT_GATE_RAM_CARGO_ENV=1
CODESCOUT_GATE_RAM_CEILING_MB=20480
CODESCOUT_GATE_RAM_WAIT_S=300
```

Every `_MB` value is in MiB.

| Key | Meaning |
|---|---|
| `CODESCOUT_GATE_RAM_POOL` | Absolute path of the RAM pool. Unset or empty means no RAM tier. |
| `CODESCOUT_GATE_RAM_SLOTS` | Number of RAM slots, `0` to `64`. `0` means no RAM slots: every lease uses the disk pool, and the lease prints no RAM-tier message. A larger number skips the RAM tier, with a message, because every unnamed lease and the evictor test the slot numbers one by one. |
| `CODESCOUT_GATE_RAM_GROWTH_MB` | Growth that the pool rule assumes for a run in a warm slot. |
| `CODESCOUT_GATE_RAM_COLD_MB` | Logical size of a cold slot. The pool rule assumes a small slot still needs `COLD` minus its size. |
| `CODESCOUT_GATE_RAM_MEM_FLOOR_MB` | `MemAvailable` that must remain after the growth of every held RAM slot. An unnamed lease that would go below it empties idle slots, the oldest first, then waits (`CODESCOUT_GATE_RAM_WAIT_S`). The evictor uses the same value as its pressure limit. |
| `CODESCOUT_GATE_RAM_WAIT_S` | Seconds that an unnamed lease waits for a busy RAM tier before it uses the disk pool. Busy means: every slot is held, or a budget is short after every idle slot was emptied. The run holds no slot while it waits. `0` uses the disk pool at once. A tier that is broken (no mount, no RAM cap) is not waited for. |
| `CODESCOUT_GATE_RAM_IDLE_MIN` | Idle minutes after which the evictor empties a slot. |
| `CODESCOUT_GATE_RAM_CARGO_ENV` | `1` exports `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_INCREMENTAL=0` in a RAM lease. An incremental slot (`CODESCOUT_GATE_RAM_INCR_SLOTS`) leaves `CARGO_INCREMENTAL` unset. A variable that the caller already set is left alone. `0` turns this off. Any other whole number also counts as off, and the tier does not warn about it. |
| `CODESCOUT_GATE_RAM_INCR_SLOTS` | Number of incremental slots: slots 1 to this number. `with-slot.sh cargo test --lib` tries them first, the one that its own checkout leased last before the others; every other run tries the plain slots first. Incremental state serves only the checkout that wrote it, so a machine with many worktrees gains from more than one. `0` means none, and so does `CODESCOUT_GATE_INCR_SLOT=off`. |
| `CODESCOUT_GATE_RAM_CEILING_MB` | When an unnamed lease finds its own RAM slot larger than this, it removes the `incremental` directories, and empties the slot when it is still larger, so that run builds cold. The check comes before the pool rule, so the rule sees the small slot. A named `--slot ram-N` is never emptied. Cargo keeps the outputs of a superseded build, and a source change re-links every integration test, so a warm slot grows 8 to 11 GB in one run (pool log, 2026-11-21 and 22). The default is a full tree (11.3 GB measured) plus one such generation. A cold RAM run costs about 2.5 minutes more than a warm one. `CODESCOUT_SLOT_CEILING_MB` does not apply to the RAM tier: its default of 49152 is above the whole pool. |

### File format

`ram_tier_load_config` parses the file. It never sources the file.

- Write plain `KEY=VALUE` lines. Do not write `export`, indentation, spaces around `=`, or quotes.
- Use the exact key names from the table.
- The parser ignores blank lines and lines that start with `#`.
- The parser ignores every line that does not start with `CODESCOUT_GATE_RAM_`. This includes a line with `export` or with indentation. It ignores them silently, so such a key has no effect.
- A line that starts with `CODESCOUT_GATE_RAM_` must match `^CODESCOUT_GATE_RAM_[A-Z_]+=[^[:space:]]*$`. Otherwise the whole RAM tier is skipped, with a message that names the file and the line.
- A trailing space or a CRLF line ending breaks that match. The RAM tier is then skipped, with a message.
- A misspelled key that matches that shape (uppercase letters and underscores only) is ignored silently. For example, `CODESCOUT_GATE_RAM_SLOT=3` does nothing.
- A quote is part of the value. A quoted number is not a whole number, and a quoted path is not absolute. Both skip the RAM tier, with a message.
- `CODESCOUT_GATE_RAM_POOL=` with an empty value counts as "not configured". The tier stays off, and nothing is printed.
- A number must be a whole number of 1 to 12 digits. A value such as `48G`, or an empty number, skips the RAM tier, with a message that names the key and the value. The gate then uses the disk pool. `CODESCOUT_GATE_RAM_SLOTS` is further limited to 64: `65` or `99999999999` skips the RAM tier the same way, with `CODESCOUT_GATE_RAM_SLOTS must be 0 to 64`.
- A non-empty environment variable of the same name overrides the value in the file.
- With neither `XDG_CONFIG_HOME` nor `HOME` set (an `env -i` run), there is no config directory and no file is read. The environment variables can still name the whole config.

Each skip writes one line to stderr. The line starts with `<who>: RAM tier skipped: ` and names the cause. Most lines end with the knob that controls the cause. Besides the config and mount causes above, a lease prints a skip line in these cases:

- All the RAM slots are held for the whole of `CODESCOUT_GATE_RAM_WAIT_S`. The line is `RAM tier skipped: all N RAM slots are held (CODESCOUT_GATE_RAM_SLOTS)`, and the run uses the disk pool. When the wait starts, the line says `RAM tier busy` and gives the same cause.
- The pool directory cannot be made or written by your user. The line names the pool and `CODESCOUT_GATE_RAM_POOL`. The shell's own `mkdir:` or `Permission denied` text is not shown.
- The pool budget does not cover the held slots (see the next section).

### The pool rule

The RAM slots share one filesystem and one RAM cap. A lease counts every held RAM slot, this lease included. For each of them it computes the growth that is still to come, in MiB:

    need = max(GROWTH_MB, COLD_MB - size)

`size` is the `du -sm` size of the slot. The lease is admitted when all three budgets cover the sum of the needs:

- The free space that `df -Pm` reports for the pool is at least the sum.
- The RAM left, `mem_limit - mem_used_total` from `mm_stat` in MiB, is at least the sum times 10 divided by 22. In other words, the RAM left is at least the sum divided by 2.2.
- `MemAvailable`, less the sum divided by 2.2, is at least `CODESCOUT_GATE_RAM_MEM_FLOOR_MB`. A held slot may still grow, so its growth is reserved before a new slot starts.

A slot that no run holds is not counted. When a budget is short, the lease empties idle slots, the oldest `.codescout-lessee` stamp first, and checks again after each one. It never empties its own slot. If the budgets still fail, the lease releases the RAM slot, waits up to `CODESCOUT_GATE_RAM_WAIT_S` seconds, and tries again every `CODESCOUT_GATE_POOL_POLL_S` seconds. Then it uses the disk pool, with a message that names the budget that failed.

### The disk pool, when the RAM tier gives a lease up

A lease that ends on the disk pool takes the same two build settings as a RAM lease: `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_INCREMENTAL=0`. The caller's own value of either one wins. Disk slot 1 is the exception, as the incremental RAM slots are: it leaves `CARGO_INCREMENTAL` unset, and `with-slot.sh cargo test --lib` tries it first (`CODESCOUT_GATE_INCR_SLOT=off` makes it a plain slot). `CODESCOUT_GATE_DISK_CARGO_ENV=0` turns them off for disk leases. Without them a disk slot held 29 to 31 GB, and a RAM slot 11 to 13 GB for the same code (pool log, 2026-12-14 to 15).

An unnamed disk lease must also leave the disk free space. The pool may hold at most its own size, plus the free space that `df -Pm` reports for it, less `CODESCOUT_GATE_DISK_MIN_FREE_MB` (default 20480). The lease empties free slots, largest first, to meet this and the older `CODESCOUT_GATE_DISK_BUDGET_MB`. If it still does not fit, the lease exits 2 and runs nothing. `CODESCOUT_GATE_DISK_MIN_FREE_MB=0` turns this rule off, and so does a `df` that fails.

The disk pool holds at most `CODESCOUT_GATE_POOL_MAX` unnamed leases at once (default 2, `0` turns the bound off). An unnamed lease tries slot-0 and slot-1 only. When both are held it exits 2, runs nothing, opens no lock for a third slot and names the setting. A named slot (`--slot N`) is never bounded. `CODESCOUT_GATE_POOL_KEEP` defaults to 2 for the same reason: a free slot numbered 2 or higher is a leftover of a burst, and the next lease removes it. The budget above bounds the sum of the slots; this bound caps their number, so the worst case is two cold builds (`CODESCOUT_GATE_DISK_COLD_MB` each, default 12288) and not one per session (2026-12-20: two held slots and a third run owed three cold builds at the old default of 32768, 65536M over a 21536M limit, and the run was refused). The default of 12288 is what a slot is expected to reach, not the most it may reach: the median of 613 finished disk runs was about 10200 MiB and the largest 13935 (pool log, 2026-12-19 to 26), and the free space that `CODESCOUT_GATE_DISK_MIN_FREE_MB` keeps holds the difference.

A machine with 40 to 96 GiB of memory has eight disk trees instead of two (the default of both settings above). Tree 0 is plain, for `gate.sh`. Trees 1 to 7 are incremental, and every `with-slot.sh` run takes the one that its checkout leased last, else the one leased longest ago. The trees only hold state; the bound on builds below says how many run. A tree that nobody leased for `CODESCOUT_SLOT_IDLE_MIN` minutes goes, and the free-space rule above still empties free ones. Measured on 2026-12-30 (54 GiB, 24 threads): the one incremental slot changed checkout in each of its 15 leases, so its state served nobody.

A slot may hold at most `CODESCOUT_SLOT_CEILING_MB` (default 15360) between runs. A lease that finds its slot over the ceiling removes the `incremental` directories, and empties the slot only when it is still over, so that run builds cold. With two slots the pool holds at most 30 GB. The ceiling fits the build settings above: with `CODESCOUT_GATE_DISK_CARGO_ENV=0` a slot is about twice as large and needs a higher one.

The memory of the machine sets how many builds run at a time. Under 40 GiB it is one. From 40 to 96 GiB it is two, and a third runs beside them only if 30 GiB was available when it started, because one `rustc` of this crate peaks at 11 to 15 GB. At or over 96 GiB there is no bound. `CODESCOUT_GATE_BUILDS=N` in `~/.config/codescout/gate-pool.env` sets another number, with no extra build, and `0` turns the bound off (the environment wins over the file). The older `CODESCOUT_GATE_ONE_BUILD=1` and `=0` are still read, as 1 and 0. Every unnamed lease, a run with a preset `CARGO_TARGET_DIR`, `scripts/rb.sh` and `scripts/mutation-probe.sh` then take a permit first, the lock `<pool>/turn.lock` or `<pool>/turn-<n>.lock`, and hold it until they end. A run that finds them all held says who holds it, holds no slot, and waits as for a full pool (`CODESCOUT_GATE_POOL_WAIT_S`, `CODESCOUT_GATE_POOL_POLL_S`). The runs wait in a queue, first in, first out. A run behind others gives up at `CODESCOUT_GATE_POOL_WAIT_S`; the first in line keeps its place up to twice that, so a run that reaches the front always gets at least one whole wait there. A run that gives up loses its place, exits 2 and runs nothing, and its message names the setting to raise. The pool log records `turn_waited` and `turn_refused`. It is not the same as `CODESCOUT_GATE_POOL_MAX=1`, which drops slot 1, the incremental one, and does not see a release build. Three things go round it: a named slot, a `cargo` command that no script started, and a worktree with scripts from before 2026-12-26. A language server is one more: rust-analyzer runs `cargo check` on the whole workspace when it starts. codescout does not read those results, so on such a machine put `checkOnSave = false` in `~/.config/rust-analyzer/rust-analyzer.toml` (an editor loses its cargo errors too).

Every lease, of either tier and named or not, first checks memory. While `MemAvailable` is under `CODESCOUT_GATE_MEM_FLOOR_MB` (default 6144), it waits and holds no slot. It checks again every `CODESCOUT_GATE_MEM_POLL_S` seconds (default 10), for at most `CODESCOUT_GATE_MEM_WAIT_S` seconds (default 1800). If memory is still under the floor at the end, the lease exits 2 and runs nothing. `0` turns the floor off, and so does a meminfo that cannot be read. The reason: an OOM killer stops a compile first, and cargo then reports only `terminated by signal 15`. On 2026-12-21 a `with-slot.sh` rustc started with 2 GiB available and 11 compiles of other sessions running. earlyoom stopped it at 1.7 GiB RSS. A rustc of this crate was measured at 6.4 GB RSS. The pool log records `mem_waited` and `mem_refused`.

An unnamed disk lease that finds the pool full (`CODESCOUT_GATE_POOL_MAX`), or over the disk budget while another run holds a slot, waits for that run instead of exiting 2 at once, and holds no slot while it waits. It tries again every `CODESCOUT_GATE_POOL_POLL_S` seconds (default 10), for at most `CODESCOUT_GATE_POOL_WAIT_S` seconds (default 1800; `0` refuses at once, as before). When the wait ends with the pool still full, it prints the refusal once, exits 2 and runs nothing. A budget that no peer can cure (no other slot is held, so the disk is simply short) refuses at once, and so does a named slot. This wait has no queue, so a run that polls late can lose the freed slot to another. A machine that bounds its builds has more trees than permits, so its runs wait in the queue described above instead. The pool log records `pool_waited`, and `pool_full` or `disk_refused` when the wait ends in a refusal. The reason: on 2026-12-19 to 21 two peers held the pool and every other `with-slot.sh` and `gate.sh` run exited 2 and had to be started again by hand (a run piped through `tail` even hid the exit status).

A leased build runs `rustc` through `scripts/slot-bin/rustc-wrapper` when the checkout names `sccache` in `.cargo/config.toml`. The wrapper removes `CARGO_TARGET_DIR` and `CARGO_INCREMENTAL` from the environment of `sccache`, which hashes every `CARGO_*` variable, so slots share compiled dependencies. Under `with-slot.sh` it also compiles the crate `codescout` with the parallel frontend, `-Zthreads=8` (`CODESCOUT_RUSTC_THREADS`; `0` turns it off, the default under 40 GiB and from 96 GiB up). The flag is unstable, so that crate gets `RUSTC_BOOTSTRAP=1`: code that uses an unstable feature then compiles there and fails in the gate. `gate.sh`, `rb.sh` and CI never use it, also inside a `with-slot.sh` lease, and both scripts drop the workspace units of a tree that was built with it (the file `.codescout-rustc-threads` marks one). Measured on 2026-12-30 with other builds running: the `--lib` test binary took 95 and 99 s against 161 and 181 s, and a rebuild after a one-line edit 45 and 46 s against 57 and 60 s.

A slot is emptied when its build settings change. Cargo puts the debug level and the incremental switch into the hash of every unit. After a change, a tree keeps the old outputs beside the new ones. A small crate held 71 MB after the change, and 55 MB when built cold with the new settings (2026-12-15). Each unnamed lease, RAM or disk, records the two values in `<slot>/.codescout-build-env`. It empties the slot, except the `.codescout-*` stamps, when the record differs. It does the same when the slot holds files and has no record, which is a slot that an older version built. A fresh slot is only stamped. A named slot (`--slot N`) is never emptied for this. `RUSTFLAGS` is not in the record: its effect was not measured.

### Settings of a machine outside the config file

No checkout holds these values, and a machine that sets none of them builds on disk. Prefer the form with `ram`: it can go to a machine of another size as it is.

| Setting | Where | Value |
|---|---|---|
| Swap in RAM | `/etc/systemd/zram-generator.conf`, `[zram0]` | `zram-size = ram * 3 / 8`. When zram0 is full, new swap goes to a swapfile on the SSD. |
| Temp files of the agents | `TMPDIR` in the `env` of each `settings.json` of Claude Code | A folder on disk. A machine with much memory, and a timer that empties `/tmp`, can use the tmpfs `/tmp`: a test suite of 1920 MB of disk writes then wrote 31 MB. |
| Temp files of the tests | `.cargo/config.local.toml`, `[env] TMPDIR` (not in git) | With no file the gate uses `/dev/shm`. A machine with little memory names a folder on disk. |
| Hugepages | `/etc/tmpfiles.d/`, `transparent_hugepage/enabled` | `madvise`. On `always` the kernel of the 125 GiB machine swapped 12 to 28 GB in 5 minutes with tens of GiB free. Not measured on another machine. |

## 4. The evictor timer (as your user)

A lease empties idle RAM slots only when a gate runs. Something else must run when no gate does. `scripts/gate-ram-evict.sh` is that script. It takes no arguments. Point the timer at your main checkout, not at a worktree that you may delete.

Create `~/.config/systemd/user/codescout-gate-ram-evict.service`:

```ini
[Unit]
Description=Empty idle slots of the codescout gate RAM tier

[Service]
Type=oneshot
ExecStart=<checkout>/scripts/gate-ram-evict.sh
```

Create `~/.config/systemd/user/codescout-gate-ram-evict.timer`:

```ini
[Unit]
Description=Run the codescout gate RAM evictor every 30 seconds

[Timer]
OnBootSec=1min
OnUnitActiveSec=30s
AccuracySec=5s

[Install]
WantedBy=timers.target
```

Then run these commands as your user:

```
systemctl --user daemon-reload
systemctl --user enable --now codescout-gate-ram-evict.timer
loginctl enable-linger <user>
```

Without linger, the user manager stops at your last logout, and the timer stops with it. Idle RAM then stays pinned.

The service reads `${XDG_CONFIG_HOME:-$HOME/.config}` from the environment of the user manager. If you set `XDG_CONFIG_HOME` in a shell only, the service does not see it. Variables such as `CODESCOUT_GATE_RAM_SLOTS` that you export in a shell also do not reach the service. Put them in `gate-pool.env`.

### What the evictor does

The evictor checks each slot from `slot-0` to `slot-<SLOTS-1>`. It empties a slot only when both of these are true:

- `flock -n` takes the slot lock. A slot that a run holds is never emptied. The lock is the only proof that the slot is idle.
- The slot is due, for one of these reasons:
  - The `.codescout-lessee` stamp is `CODESCOUT_GATE_RAM_IDLE_MIN` minutes old or older.
  - The slot has no stamp. A slot with no stamp counts as the oldest.
  - `MemAvailable` is below `CODESCOUT_GATE_RAM_MEM_FLOOR_MB`. Then the unheld slots go one at a time, the one leased longest ago first, until `MemAvailable` is at the floor or no unheld slot is left.

The evictor removes the slot directory under the lock. It leaves the lock file. It skips a slot that has no lock file. It prints one line to stdout for each emptied slot.

If it cannot read `MemAvailable`, it prints a note to stderr on each run. An unreadable `MemAvailable` does not count as pressure.

If `flock -n` on a slot lock fails with a status other than 1 (1 means a run holds the slot), the evictor prints `flock failed with exit N` to stderr and skips that slot. The exit code does not change.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Nothing is due, slots were emptied, or the tier is not configured. |
| 1 | A removal failed. |
| 2 | An argument was given, `flock` is missing, `slot-pool.sh` did not load, or the config is invalid. Also: the pool is not a zram mount, the device has no RAM cap, or `mm_stat` is unreadable. |

Exit 2 for "not a zram mount" makes the timer unit go failed on every tick while the mount is down.

`CODESCOUT_GATE_RAM_SLOTS=0` makes the evictor exit 0 before it checks the mount. A pool that is not a zram mount is therefore not reported when the slot count is zero.

### Two limits of the idle rule

1. The idle clock runs from the start of the last lease, not from its end. The stamp (`.codescout-lessee`) is written when the lease starts. A run that lasts longer than `CODESCOUT_GATE_RAM_IDLE_MIN` is due as soon as it releases its slot.
2. A lease from outside a git tree leaves no stamp. `slot_evict_foreign_members` removes the stamp when the lessee is empty. That slot counts as due at the next timer tick after it becomes idle.

## 5. Naming a RAM slot

`scripts/with-slot.sh --slot ram-N` names exactly one RAM slot. A named slot never falls back to the disk pool, and the pool rule does not apply to it. The command stops with exit 2 when the tier is not configured or admitted, `N` is out of range, the slot directory does not exist, or the slot is held.

`scripts/with-slot.sh --ram <command>` takes any free RAM slot and never a disk slot. With none free it waits as an unnamed lease does (`CODESCOUT_GATE_RAM_WAIT_S`), and then the command runs with no lease, so cargo builds in the `target/` of its checkout.

`scripts/mutation-probe.sh` runs a `cargo` command this way. The mutated source stays in its own worktree; only the build moves off the SSD. On a machine with no RAM tier nothing changes: the probe keeps its own `target/`, because in the one incremental disk slot a probe and the runs of the session would empty each other's state. A probe that runs a script or a wrapper in place of `cargo` gets no slot from the probe.

## 6. Go-live checks

Do these five checks on the machine before you rely on the tier.

1. **A green gate in a RAM slot.** Run `./scripts/gate.sh` with `CARGO_TARGET_DIR` unset. A preset `CARGO_TARGET_DIR` bypasses the tier completely, for `gate.sh` and for `with-slot.sh`. The output must contain a line that starts with `gate.sh: tier RAM (zram1)`, a pool line that starts with `gate.sh: RAM pool total`, and `GATE EXITS` must show all lanes at 0. The design measurements ran the test lanes as `--no-run` only.
2. **Discard frees RAM.** Run `cat /sys/block/zram1/mm_stat` and note field 3 (`mem_used_total`). Delete an idle slot under its lock: `flock -n /var/cache/codescout-gate-ram/pool/slot-0.lock rm -rf /var/cache/codescout-gate-ram/pool/slot-0`. A failed `flock -n` means a run holds the slot. Wait, then retry. Run `sync`. Read `mm_stat` again. Field 3 must fall. The fall can lag until the next journal commit.
3. **The real ratio.** With a full slot, divide field 1 (`orig_data_size`) by field 3. The result must stay above 2.2. A lower ratio means the RAM cap can fill before the filesystem does.
4. **Growth of a warm slot.** Run the gate several times, and once after a `Cargo.lock` change. Measure the slot with `du -sm`. The growth per run must stay under `CODESCOUT_GATE_RAM_GROWTH_MB` (4096).
5. **The pool unit follows the mount.** Run it when no gate runs. As root, run `systemctl restart systemd-zram-setup@zram1.service`. This empties the device and every slot. Then check that `/var/cache/codescout-gate-ram/pool` exists again and that `tune2fs -l /dev/zram1` shows `Reserved block count: 0`. If the mount does not return by itself, or the pool directory is missing, the unit in section 2 does not deliver "after each mount". Start the mount unit by hand and fix the unit. A pass may come from `Requires=` propagation alone, and then it does not prove the `WantedBy=` link to the mount unit.
