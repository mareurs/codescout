# scripts/slot-pool.sh — the leased pool of build trees behind scripts/gate.sh,
# scripts/with-slot.sh and scripts/mutation-probe.sh. SOURCE it; it runs nothing itself.
# The opt-in RAM tier below is set up per machine as docs/conventions/gate-ram-tier.md says.
#
# A run takes the lowest-numbered free slot and holds a `flock` on it until it exits, so
# a tree is reused by whichever run comes next rather than kept per session: keying on
# the session id left 323G in 17 trees on 2026-09-24 (bug 1da62c896d649aa6). The lock
# sits on an fd every child inherits, deliberately WITHOUT `flock -o`: with `-o`,
# SIGKILLing the leasing script frees the slot while its cargo is still writing into it;
# without it, a daemon started mid-run (sccache, measured) pins one slot, which costs disk
# and never correctness (bug-fix-session-log:F-173).
#
# A pool of long-lived trees needs two more bounds, and `slot_tend` applies both on every
# lease (bug 503fa887ab0ec144). Cargo never garbage-collects a target dir, so one slot
# grows toward the longest-lived tree on the machine: 104G measured beside a 17G slot on
# 2026-09-24. A slot over CODESCOUT_SLOT_CEILING_MB therefore loses its incremental state, and
# is emptied when it is still over: that one run builds cold. And the high-water mark never fell, so free slots numbered KEEP or
# higher are removed by the next run to come along.
#
# A third bound is by cause, not by size or count: `slot_evict_foreign_build_scripts` removes
# a compiled build script whose recorded CARGO_MANIFEST_DIR is another checkout's, because
# cargo shares one script across checkouts and a 4 MB stale one is invisible to a size rule
# (bug f1162428494d0ad1).
#
# A fourth bound is the same cause for the workspace crates themselves: `slot_evict_foreign_members`
# stamps the slot with the checkout that last leased it and, when the lessee changes, removes
# every compiled unit that is not proven to be a registry or git dependency's, because cargo
# trusts a fingerprint by mtime and a checkout older than the slot's last build is handed
# the other checkout's compiled crate (bug 2026-10-16, E0432 on a module the source declares).
#
# A fifth bound is by time: `slot_tend` removes a FREE slot whose `.codescout-lessee` stamp is older
# than CODESCOUT_SLOT_IDLE_MIN minutes (default 360, 0 = off), because a slot that stays under the ceiling
# and below KEEP otherwise keeps its tree for ever once its lessee is gone (bug e7442516ad9fa057).
# A slot with no stamp has an unknown age and is kept; the RAM tier has its own idle rule.
#
# THE LOCK IS THE ONLY PROOF A TREE IS IDLE, which is why the pruning lives here and not
# in a cron job or a warning. `flock -n` succeeding is the one observation that no leased
# run is inside a slot, so every removal happens under that lock. A tree with no lock
# file (a session that typed its own CARGO_TARGET_DIR, bug 097aa5ca2222a91d) cannot be
# proven idle, and nothing here touches it.
#
# LOCK FILES ARE NEVER UNLINKED. A run that opened `slot-N.lock` just before the unlink
# could lock the orphaned inode while the next run creates and locks a new file, and two
# runs would each hold "slot-N". An empty file per slot number ever reached is the cost.

[ "${BASH_SOURCE[0]}" = "$0" ] && { echo "slot-pool.sh: source this file, do not run it" >&2; exit 2; }

# The most a slot may hold between runs. 613 finished disk runs (pool log, 2026-12-19 to 26) peaked at 13935 MiB, with
# the build settings of lease_gate_target. Two slots (CODESCOUT_GATE_POOL_MAX, and KEEP to match) then hold at most 30G.
# A caller that builds without those settings makes a larger tree and sets its own default (mutation-probe.sh).
SLOT_CEILING_MB_DEFAULT=15360

# A free slot whose lessee stamp is older than this many minutes is removed (bug e7442516ad9fa057:
# 22G sat idle for three days, because a size ceiling and a count never expire a small,
# low-numbered slot). 0 turns the rule off. Measured against the stamp, not the tree: a tree is
# rewritten by every build, the stamp only by a lease. The default is 6 hours: on 2026-11-22 three
# disk slots held 129G on a root disk with 76G free, and a three-day limit never expired any of them.
# CODESCOUT_SLOT_IDLE_DAYS (whole days) is still read; CODESCOUT_SLOT_IDLE_MIN wins when both are set.
SLOT_IDLE_MIN_DEFAULT=360

# Slot 1, in the disk pool and in the RAM tier, is the incremental slot: a lease that ends in it leaves
# CARGO_INCREMENTAL unset, every other slot gets
# CARGO_INCREMENTAL=0. The setting belongs to the slot number, so no slot is emptied for a change of settings
# (slot_reset_on_settings_change), and a caller that sets SLOT_PREFER_INCR=1 (with-slot.sh, for `cargo test --lib`)
# is offered slot 1 first; it takes the other one when slot 1 is held. 2026-12-26, pool log: a rebuild after an edit of
# one file took 91 to 113 s with incremental state and 203 to 242 s without. CODESCOUT_GATE_INCR_SLOT=off turns it off.
# On a 64-thread machine (2026-12-28) such a rebuild took 32 s in disk slot 1 and 134 s in a plain RAM slot.
# Its incremental state has no limit of its own: it is the first thing slot_tend (disk) and
# ram_slot_ceiling (RAM) remove from a slot over the ceiling.
# Design: docs/superpowers/specs/2026-12-26-one-incremental-slot-design.md
# The RAM tier can hold more of them: slots 1 to CODESCOUT_GATE_RAM_INCR_SLOTS (default 1). The state serves only the
# checkout that wrote it, so ram_slot_order offers a `--lib` run the slot of its own checkout first. In the pool log of
# that machine (6174 `--lib` runs, simulated) 45% found their state with one such slot, 84% with 3 and 89% with 4.
# A mid-size machine (machine_is_mid) has MID_POOL_TREES disk trees, and slots 1 and up are all incremental. 2026-12-30:
# slot 1 changed checkout in each of its 15 leases, so its state served nobody, and a first incremental build took 168 s
# against 97 s without. With a tree per checkout the state is there for the next edit.
SLOT_INCR_N=1

# The pool log (scripts/gate_pool_log.py, bug 1a6ad4aa9d098477): what each lease decided and how its slot grew, so a
# full pool can be explained afterwards. The path is fixed when this file is sourced, because a caller may `cd`.
GATE_POOL_LOG_PY="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd)/gate_pool_log.py"
RUSTC_WRAPPER_SH="${GATE_POOL_LOG_PY%/*}/slot-bin/rustc-wrapper"

# gate_pool_event <event> [key=value ...] — append one line to the pool log. Best effort: it prints nothing, takes no
# lock and never changes a return status. CODESCOUT_GATE_POOL_LOG=off turns it off.
gate_pool_event() {
    [ "${CODESCOUT_GATE_POOL_LOG:-}" = off ] && return 0
    [ -r "$GATE_POOL_LOG_PY" ] && command -v python3 >/dev/null 2>&1 || return 0
    python3 -I "$GATE_POOL_LOG_PY" event "$@" </dev/null >/dev/null 2>&1 || true
    return 0
}

# gate_pool_watch <who> — follow THIS lease until the process that holds it ends: a `lease` line now, a `sample` line
# every 30 s with the sizes of the slots, an `end` line with the growth and the build variants it made. The watcher is
# detached, closes every inherited descriptor (one may be the slot lock, which it must never hold), and stops when
# this shell, or the command it `exec`s into, is gone. The leader is `$$`: with-slot.sh `exec`s the command, which keeps
# the pid, so the watcher follows the command and not a shell that no longer exists. Call it holding a lease, after
# SLOT_DIR, GATE_POOL and GATE_TIER are set.
gate_pool_watch() {
    local launcher=()
    [ "${CODESCOUT_GATE_POOL_LOG:-}" = off ] && return 0
    [ -r "$GATE_POOL_LOG_PY" ] && command -v python3 >/dev/null 2>&1 || return 0
    [ -n "${SLOT_DIR:-}" ] && [ -n "${GATE_POOL:-}" ] && [ -n "${GATE_TIER:-}" ] || return 0
    ! command -v setsid >/dev/null 2>&1 || launcher=(setsid)
    # The lock fds (the slot's, and the machine turn's) are closed in the child BEFORE python starts: a copy that
    # lived through python's start-up (tens of milliseconds) showed the slot as held after a short command had
    # ended (tests/gate-slot.sh case Y).
    ( [ -z "${SLOT_FD:-}" ] || exec {SLOT_FD}>&-
      [ -z "${GATE_TURN_FD:-}" ] || exec {GATE_TURN_FD}>&-
      exec ${launcher[@]+"${launcher[@]}"} python3 -I "$GATE_POOL_LOG_PY" watch --pid "$$" --pool "$GATE_POOL" \
          --tier "$GATE_TIER" --slot-dir "$SLOT_DIR" --who "${1:-}" ) </dev/null >/dev/null 2>&1 &
    disown 2>/dev/null || true
    return 0
}

# slot_lease <pool> <prefix> <who> [slot] [max] — take the lowest free slot, or exactly <slot>,
# and hold it on an fd every child inherits. Sets SLOT, SLOT_FD and SLOT_DIR. Returns 2,
# holding nothing, when flock cannot run, or when a named slot is held, absent or malformed.
# With <max> (a whole number) and no <slot> the search is bounded: it tries 0 … max-1 only,
# opens no lock file for a slot numbered <max> or higher, and returns 1, holding nothing, when
# every one of them is held. <max> is ignored for a named slot; the caller range-checks that.
# <first> (slot numbers with spaces between, for an unnamed lease) are tried in that order before slot 0; a number that
# <max> excludes is passed over.
slot_lease() {
    local pool="$1" prefix="$2" who="$3" only="${4:-}" max="${5:-}" first="${6:-}" rc n
    mkdir -p "$pool" || return 2
    SLOT=0
    if [ -n "$only" ]; then
        # A named slot is for repairing or inspecting THAT tree, so it is never swapped for
        # another: bug f1162428494d0ad1 cleaned the wrong slot because the lease picked
        # whichever was free. Held, absent and malformed are three refusals, each naming itself.
        case "$only" in *[!0-9]*) echo "$who: --slot wants a whole slot number, got '$only'" >&2; return 2 ;; esac
        [ -d "$pool/$prefix$only" ] || { echo "$who: no slot $prefix$only in $pool" >&2; return 2; }
        SLOT="$only"
        exec {SLOT_FD}>"$pool/$prefix$SLOT.lock" || return 2
        flock -n "$SLOT_FD"; rc=$?
        if [ "$rc" -ne 0 ]; then
            if [ "$rc" -eq 1 ]; then echo "$who: $prefix$only is held by another run; nothing was run" >&2
            else echo "$who: flock failed with exit $rc" >&2; fi
            return 2
        fi
        SLOT_DIR="$pool/$prefix$SLOT"
        return 0
    fi
    for n in $first; do
        [ -z "$max" ] || [ "$n" -lt "$max" ] || continue
        exec {SLOT_FD}>"$pool/$prefix$n.lock" || return 2
        if flock -n "$SLOT_FD"; then SLOT="$n"; SLOT_DIR="$pool/$prefix$SLOT"; return 0; fi
        exec {SLOT_FD}>&-   # held, or no flock: the search below tells the two apart
    done
    while :; do
        # Checked before the open: the bound must also keep the lock file from being created.
        [ -z "$max" ] || [ "$SLOT" -lt "$max" ] || return 1
        exec {SLOT_FD}>"$pool/$prefix$SLOT.lock" || return 2
        flock -n "$SLOT_FD"; rc=$?
        [ "$rc" -eq 0 ] && break
        exec {SLOT_FD}>&-
        # Exit 1 means held; anything else (flock missing, say) would loop forever.
        [ "$rc" -eq 1 ] || { echo "$who: flock failed with exit $rc" >&2; return 2; }
        SLOT=$((SLOT + 1))
    done
    SLOT_DIR="$pool/$prefix$SLOT"
}

# slot_stamp_older_than <stamp> <minutes> — true when <stamp> exists and was last written more than <minutes>
# minutes ago. False for 0 minutes (the rule is off), for a missing stamp (age unknown) and for a bad number.
slot_stamp_older_than() {
    case "$2" in ''|*[!0-9]*) return 1 ;; esac
    [ "$((10#$2))" -gt 0 ] || return 1
    [ -e "$1" ] || return 1
    [ -n "$(find "$1" -maxdepth 0 -mmin "+$((10#$2))" 2>/dev/null)" ]
}

# slot_tend <who> <pool> <prefix> <keep-var> <keep-default> <tree> <remove-fn>
# Call it holding a lease. When <tree> has outgrown CODESCOUT_SLOT_CEILING_MB, removes its incremental
# state, and empties it when it is still over,
# then hands every FREE slot numbered KEEP or higher to <remove-fn>, under that slot's
# lock. KEEP is read from the variable named <keep-var>. Then removes a FREE slot whose
# lessee stamp is older than CODESCOUT_SLOT_IDLE_MIN minutes (default 360, 0 = off; the older
# CODESCOUT_SLOT_IDLE_DAYS, in whole days, is used only when IDLE_MIN is unset). Returns 2, having removed
# nothing, when any of these numbers is not a whole number: a typo such as `48G` would otherwise
# switch the bound off without a word.
slot_tend() {
    local who="$1" pool="$2" prefix="$3" keep_var="$4" keep="${!4:-$5}" tree="$6" remove="$7"
    local ceiling="${CODESCOUT_SLOT_CEILING_MB:-$SLOT_CEILING_MB_DEFAULT}" size lock n fd
    local idle_min="$SLOT_IDLE_MIN_DEFAULT" why stamp
    case "$ceiling" in ''|*[!0-9]*)
        echo "$who: CODESCOUT_SLOT_CEILING_MB must be a whole number of MiB, got '$ceiling'" >&2
        return 2 ;;
    esac
    case "$keep" in ''|*[!0-9]*)
        echo "$who: $keep_var must be a whole number of slots, got '$keep'" >&2
        return 2 ;;
    esac
    # Both settings are checked when set, so a typo in the one that loses is not silent either.
    if [ -n "${CODESCOUT_SLOT_IDLE_DAYS:-}" ]; then
        case "$CODESCOUT_SLOT_IDLE_DAYS" in ''|*[!0-9]*)
            echo "$who: CODESCOUT_SLOT_IDLE_DAYS must be a whole number of days (0 turns the rule off), got '$CODESCOUT_SLOT_IDLE_DAYS'" >&2
            return 2 ;;
        esac
        idle_min=$((10#$CODESCOUT_SLOT_IDLE_DAYS * 1440))
    fi
    if [ -n "${CODESCOUT_SLOT_IDLE_MIN:-}" ]; then
        case "$CODESCOUT_SLOT_IDLE_MIN" in ''|*[!0-9]*)
            echo "$who: CODESCOUT_SLOT_IDLE_MIN must be a whole number of minutes (0 turns the rule off), got '$CODESCOUT_SLOT_IDLE_MIN'" >&2
            return 2 ;;
        esac
        idle_min=$((10#$CODESCOUT_SLOT_IDLE_MIN))
    fi

    size=$(du -sm "$tree" 2>/dev/null | cut -f1)
    if [ "${size:-0}" -gt "$ceiling" ]; then
        slot_drop_incremental "$who" "$tree" "the slot is ${size}M, over the ${ceiling}M ceiling (CODESCOUT_SLOT_CEILING_MB)"
        size=$(du -sm "$tree" 2>/dev/null | cut -f1)
    fi
    if [ "${size:-0}" -gt "$ceiling" ]; then
        echo "$who: $tree is ${size}M, over the ${ceiling}M ceiling (CODESCOUT_SLOT_CEILING_MB); emptying it, so this run builds cold" >&2
        rm -rf -- "$tree"
    fi

    for lock in "$pool/$prefix"[0-9]*.lock; do
        n="${lock##*/"$prefix"}"; n="${n%.lock}"
        # Lock files outlive their slots, so without this every run would re-report every
        # slot ever reclaimed.
        [ -e "$pool/$prefix$n" ] || continue
        # A slot is a candidate for one of two causes: it is numbered KEEP or higher, or its
        # lessee stamp is older than the idle limit. The lock decides the rest.
        stamp="$pool/$prefix$n/.codescout-lessee"
        if [ "$n" -ge "$keep" ] 2>/dev/null; then why=keep
        elif slot_stamp_older_than "$stamp" "$idle_min"; then why=idle
        else continue
        fi
        exec {fd}>"$lock" || continue
        # Our own slot fails here too: flock conflicts across open file descriptions,
        # even within one process.
        if flock -n "$fd"; then
            if [ "$why" = keep ]; then
                echo "$who: reclaimed free slot $prefix$n; slots from $keep up are kept only while in use ($keep_var)" >&2
                "$remove" "$pool/$prefix$n"
            # The stamp is read again under the lock: a lease that finished between the first
            # read and the lock has restamped the slot, and that slot is not idle.
            elif slot_stamp_older_than "$stamp" "$idle_min"; then
                echo "$who: removing idle slot $prefix$n, its lessee stamp is older than $idle_min minutes (CODESCOUT_SLOT_IDLE_MIN)" >&2
                "$remove" "$pool/$prefix$n"
            fi
        fi
        exec {fd}>&-
    done
}

slot_remove_dir() { rm -rf -- "$1"; }

# checkout_target_tend <who> <checkout> — bound the `target/debug` of the MAIN checkout that <checkout>
# belongs to. It is not a slot, so nothing above reaches it, and cargo never removes anything from a
# target dir (146G on 2026-12-11, 81G of it incremental state). Over CODESCOUT_TARGET_CAP_MB (default
# 40960, 0 = off) it is removed, and the next local build there starts cold. A directory whose cargo
# locks are held is left for a later run. Returns 2 only for a cap that is not a whole number.
checkout_target_tend() {
    local who="$1" checkout="$2" cap="${CODESCOUT_TARGET_CAP_MB:-40960}"
    local common target tree size lock fd busy=0 doomed
    local -a fds=()
    case "$cap" in ''|*[!0-9]*)
        echo "$who: CODESCOUT_TARGET_CAP_MB must be a whole number of MiB (0 turns the rule off), got '$cap'" >&2
        return 2 ;;
    esac
    [ "$((10#$cap))" -gt 0 ] || return 0
    common=$(git -C "$checkout" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || return 0
    case "$common" in */.git) target="${common%/.git}/target" ;; *) return 0 ;; esac
    tree="$target/debug"
    # A link points somewhere this rule knows nothing about.
    if [ -L "$target" ] || [ -L "$tree" ]; then return 0; fi
    # What an earlier run renamed and could not finish removing.
    rm -rf -- "$tree".reclaim.* 2>/dev/null
    [ -d "$tree" ] || return 0
    size=$(du -sm "$tree" 2>/dev/null | cut -f1)
    [ "${size:-0}" -gt "$((10#$cap))" ] || return 0

    # A running cargo holds a flock on these. All of them must be free.
    for lock in "$tree"/.cargo*-lock; do
        [ -f "$lock" ] || continue
        if ! { exec {fd}<"$lock"; } 2>/dev/null; then busy=1; break; fi
        fds+=("$fd")
        flock -n "$fd" || { busy=1; break; }
    done
    # Renamed while the locks are held, removed after: a build that starts meanwhile gets a fresh
    # directory instead of one that is disappearing under it.
    doomed="$tree.reclaim.$$"
    if [ "$busy" -eq 0 ] && ! mv -- "$tree" "$doomed" 2>/dev/null; then busy=2; fi
    for fd in "${fds[@]}"; do exec {fd}<&-; done
    case "$busy" in
        1) echo "$who: $tree is ${size}M, over the ${cap}M cap (CODESCOUT_TARGET_CAP_MB), but it is in use by a build; left for a later run" >&2 ;;
        2) echo "$who: $tree is ${size}M, over the ${cap}M cap (CODESCOUT_TARGET_CAP_MB), but could not be renamed; left alone" >&2 ;;
        0) echo "$who: $tree is ${size}M, over the ${cap}M cap (CODESCOUT_TARGET_CAP_MB, 0 = off); removing it, so the next local build there starts cold" >&2
           rm -rf -- "$doomed" || echo "$who: could not remove all of $doomed; the next run tries again" >&2 ;;
    esac
    return 0
}

# ---------------------------------------------------------------------------------------
# The RAM tier: an OPT-IN, machine-local pool of up to RAM_SLOTS build trees on a zram
# filesystem, tried before the disk pool. Design: docs/superpowers/specs/2026-10-31-gate-ram-tier-design.md.
# Nothing here runs, prints or changes an exit code unless this machine's config names a pool
# (${XDG_CONFIG_HOME:-$HOME/.config}/codescout/gate-pool.env, or CODESCOUT_GATE_RAM_POOL in the
# environment). The functions below are the admission half; every refusal sets RAM_SKIP to one
# line, "<who>: RAM tier skipped: <cause> (<knob>)", and the caller falls back to the disk pool.
#
# THE CONFIG FILE IS PARSED, NEVER SOURCED. It lives in the operator's home and holds paths, so
# sourcing it would run whatever a line says (`CODESCOUT_GATE_RAM_SLOTS=$(...)`). Each line is
# matched against a fixed shape and only the ten CODESCOUT_GATE_RAM_* keys are read; any other
# line is ignored. An environment value of the same name wins over the file's.
#
# TEST SEAMS (the suite sets them; CI has no zram device): `findmnt` is resolved through PATH;
# CODESCOUT_GATE_RAM_MEMINFO (default /proc/meminfo) and CODESCOUT_GATE_RAM_MMSTAT (default
# /sys/block/<dev>/mm_stat) replace the two kernel files.
# ---------------------------------------------------------------------------------------

# DEFAULTS FROM THE RAM OF THE MACHINE. Machines differ (32, 64 and 125 GiB here), so a default is a share of MemTotal and
# a local value wins. Only the 125 GiB machine was measured (2026-12-29); the shares carry its numbers to the others.
# Under SMALL_MACHINE_MB: no RAM slot, and one build at a time. The limit is 40 GiB, because a machine sold as 48 GB
# reports about 46 and one of 32 GB about 30. With no readable MemTotal the fixed defaults below stay.
SMALL_MACHINE_MB=40960
# From SMALL_MACHINE_MB up to here a machine runs two builds at a time, and a third with EXTRA_BUILD_MB of memory free;
# its disk pool has MID_POOL_TREES trees. One rustc of this crate peaks at 11 to 15 GB (2026-12-30, 54 GiB laptop), and
# a build that has just started has not taken its share yet, so the third needs room for two. At or over this size there
# is no bound: the RAM tier counts its own slots.
LARGE_MACHINE_MB=98304
EXTRA_BUILD_MB=30720
MID_POOL_TREES=8
machine_is_mid() {
    local ram; ram="$(machine_ram_mb)"
    [[ "$ram" =~ ^[0-9]+$ ]] && [ "$ram" -ge "$SMALL_MACHINE_MB" ] && [ "$ram" -lt "$LARGE_MACHINE_MB" ]
}
machine_ram_mb() { awk '/^MemTotal:/ { print int($2 / 1024); exit }' "${CODESCOUT_GATE_RAM_MEMINFO:-/proc/meminfo}" 2>/dev/null; }

# ram_tier_load_config <who> — read the config. Returns 0, and sets RAM_POOL RAM_SLOTS
# RAM_GROWTH_MB RAM_COLD_MB RAM_MEM_FLOOR_MB RAM_IDLE_MIN RAM_CARGO_ENV RAM_CEILING_MB RAM_INCR_SLOTS RAM_WAIT_S, when a pool is named
# and every value is valid. Returns 1 otherwise: with RAM_SKIP set when something is wrong
# (a line that is not KEY=VALUE, a value that is not a whole number, a relative pool path),
# and RAM_SKIP empty when the tier is simply not configured. A numeric value is read as
# decimal (leading zeros are not octal) and capped at 12 digits so later arithmetic cannot wrap; SLOTS
# is further capped at 64. With neither XDG_CONFIG_HOME nor HOME set there is no file to read.
ram_tier_load_config() {
    local who="$1" cfgdir="${XDG_CONFIG_HOME:-${HOME:+$HOME/.config}}" file=""
    local shape='^CODESCOUT_GATE_RAM_[A-Z_]+=[^[:space:]]*$'
    local -A fromfile=() value=() default=([POOL]="" [SLOTS]=2 [GROWTH_MB]=4096 [COLD_MB]=10240
        [MEM_FLOOR_MB]=12288 [IDLE_MIN]=60 [CARGO_ENV]=1 [CEILING_MB]=20480 [INCR_SLOTS]=1 [WAIT_S]=300)
    local line key name var n=0 total
    RAM_SKIP=""
    total="$(machine_ram_mb)"
    if [[ "$total" =~ ^[0-9]+$ ]]; then
        # One slot per 7 GiB of a third of the RAM, to the nearest: a "64 GB" machine reports about 62 GiB.
        default[SLOTS]=$(((total + 10752) / 21504))
        [ "${default[SLOTS]}" -le 64 ] || default[SLOTS]=64
        [ "$total" -ge "$SMALL_MACHINE_MB" ] || default[SLOTS]=0
        default[MEM_FLOOR_MB]=$((total / 10 > 6144 ? total / 10 : 6144))
    fi
    # No XDG_CONFIG_HOME and no HOME (an `env -i` run) leaves no directory, so no file: the
    # environment alone can still name the whole config.
    [ -z "$cfgdir" ] || file="$cfgdir/codescout/gate-pool.env"
    if [ -n "$file" ] && [ -r "$file" ]; then
        while IFS= read -r line || [ -n "$line" ]; do
            n=$((n + 1))
            case "$line" in
                ''|'#'*) continue ;;
                CODESCOUT_GATE_RAM_*) ;;
                *) continue ;;
            esac
            if [[ "$line" =~ $shape ]]; then
                fromfile[${line%%=*}]="${line#*=}"
            else
                key="${line%%[[:space:]=]*}"
                RAM_SKIP="$who: RAM tier skipped: $file line $n is not KEY=VALUE without spaces ($key)"
                return 1
            fi
        done < "$file"
    fi
    for name in POOL SLOTS GROWTH_MB COLD_MB MEM_FLOOR_MB IDLE_MIN CARGO_ENV CEILING_MB INCR_SLOTS WAIT_S; do
        var="CODESCOUT_GATE_RAM_$name"
        # Two plain slots stay for the runs that do not use incremental state.
        if [ "$name" = INCR_SLOTS ] && [ -n "$total" ] && [[ "${value[SLOTS]}" =~ ^[0-9]{1,2}$ ]]; then
            default[INCR_SLOTS]=$((10#${value[SLOTS]} > 3 ? 10#${value[SLOTS]} - 2 : 1))
        fi
        value[$name]="${default[$name]}"
        [ -z "${fromfile[$var]+set}" ] || value[$name]="${fromfile[$var]}"
        [ -z "${!var:-}" ] || value[$name]="${!var}"
    done
    [ -n "${value[POOL]}" ] || return 1
    case "${value[POOL]}" in
        /*) ;;
        *) RAM_SKIP="$who: RAM tier skipped: CODESCOUT_GATE_RAM_POOL must be an absolute path, got '${value[POOL]}'"
           return 1 ;;
    esac
    for name in SLOTS GROWTH_MB COLD_MB MEM_FLOOR_MB IDLE_MIN CARGO_ENV CEILING_MB INCR_SLOTS WAIT_S; do
        if ! [[ "${value[$name]}" =~ ^[0-9]{1,12}$ ]]; then
            RAM_SKIP="$who: RAM tier skipped: CODESCOUT_GATE_RAM_$name must be a whole number (1 to 12 digits), got '${value[$name]}'"
            return 1
        fi
    done
    # Every unnamed lease and the evictor test the slot numbers one `[ -e ]` at a time, so the shape check
    # above (12 digits) would still let a typo turn into hours of walking: cap the count where no machine
    # has a use for more (each slot is a whole build tree).
    if [ "$((10#${value[SLOTS]}))" -gt 64 ]; then
        RAM_SKIP="$who: RAM tier skipped: CODESCOUT_GATE_RAM_SLOTS must be 0 to 64, got '${value[SLOTS]}'"
        return 1
    fi
    RAM_POOL="${value[POOL]}"
    RAM_SLOTS=$((10#${value[SLOTS]})); RAM_GROWTH_MB=$((10#${value[GROWTH_MB]}))
    RAM_COLD_MB=$((10#${value[COLD_MB]})); RAM_MEM_FLOOR_MB=$((10#${value[MEM_FLOOR_MB]}))
    RAM_IDLE_MIN=$((10#${value[IDLE_MIN]})); RAM_CARGO_ENV=$((10#${value[CARGO_ENV]}))
    RAM_CEILING_MB=$((10#${value[CEILING_MB]})); RAM_INCR_SLOTS=$((10#${value[INCR_SLOTS]}))
    RAM_WAIT_S=$((10#${value[WAIT_S]}))
}

# ram_mmstat_field <n> — print field <n> (1-based) of the first line of $RAM_MMSTAT.
ram_mmstat_field() { awk -v n="$1" 'NR == 1 { print $n; exit }' "$RAM_MMSTAT" 2>/dev/null; }

# ram_tier_check_mount <who> — $RAM_POOL must sit on a /dev/zram* device whose mm_stat field 4
# (mem_limit, bytes) is above 0. A zram with no limit has no budget to check: the pool rule would
# pass forever while the device grew into RAM. Sets RAM_DEV and RAM_MMSTAT. Returns 1 with RAM_SKIP.
ram_tier_check_mount() {
    local who="$1" src dev cap
    src="$(findmnt -no SOURCE -T "$RAM_POOL" 2>/dev/null | head -n 1)"
    dev="${src#/dev/}"; dev="${dev%%[!a-z0-9]*}"      # "/dev/zram1[/sub]" -> "zram1"
    if [ "${src#/dev/}" = "$src" ] || ! [[ "$dev" =~ ^zram[0-9]+$ ]]; then
        RAM_SKIP="$who: RAM tier skipped: $RAM_POOL is not a zram mount (mount source: ${src:-none}; CODESCOUT_GATE_RAM_POOL)"
        return 1
    fi
    RAM_DEV="$dev"
    RAM_MMSTAT="${CODESCOUT_GATE_RAM_MMSTAT:-/sys/block/$RAM_DEV/mm_stat}"
    cap="$(ram_mmstat_field 4)"
    if ! [[ "$cap" =~ ^[0-9]+$ ]]; then
        RAM_SKIP="$who: RAM tier skipped: cannot read mm_stat of $RAM_DEV from $RAM_MMSTAT (CODESCOUT_GATE_RAM_POOL)"
        return 1
    fi
    if [ "$cap" -le 0 ]; then
        RAM_SKIP="$who: RAM tier skipped: $RAM_DEV has no RAM cap (mm_stat mem_limit is 0), so a budget cannot be checked; give the device a mem_limit (CODESCOUT_GATE_RAM_POOL)"
        return 1
    fi
}

# ram_mem_available_mb — print MemAvailable in whole MiB (rounded down); nothing when unreadable.
ram_mem_available_mb() {
    awk '/^MemAvailable:/ { print int($2 / 1024); exit }' "${CODESCOUT_GATE_RAM_MEMINFO:-/proc/meminfo}" 2>/dev/null
}

# ram_tier_check_floor <who> — MemAvailable must be at least RAM_MEM_FLOOR_MB, so the RAM tier
# never starts a build on a machine that is already short of memory. Returns 1 with RAM_SKIP.
ram_tier_check_floor() {
    local who="$1" avail
    avail="$(ram_mem_available_mb)"
    if ! [[ "$avail" =~ ^[0-9]+$ ]]; then
        RAM_SKIP="$who: RAM tier skipped: cannot read MemAvailable from ${CODESCOUT_GATE_RAM_MEMINFO:-/proc/meminfo}"
        return 1
    fi
    if [ "$avail" -lt "$RAM_MEM_FLOOR_MB" ]; then
        RAM_SKIP="$who: RAM tier skipped: MemAvailable ${avail}M is below the ${RAM_MEM_FLOOR_MB}M floor (CODESCOUT_GATE_RAM_MEM_FLOOR_MB)"
        return 1
    fi
}

# ram_slots_by_age [skip] — print "<mtime of the lessee stamp, 0 for none> <n>" for each RAM slot that has a lock file
# and a directory, the one leased longest ago first, ties by number; slot <skip> is left out.
ram_slots_by_age() {
    local n m
    for ((n = 0; n < RAM_SLOTS; n++)); do
        [ "$n" != "${1:-}" ] || continue
        [ -e "$RAM_POOL/slot-$n.lock" ] && [ -e "$RAM_POOL/slot-$n" ] || continue
        m="$(stat -c %Y -- "$RAM_POOL/slot-$n/.codescout-lessee" 2>/dev/null)" || m=0
        echo "${m:-0} $n"
    done | sort -k1,1n -k2,2n
}

# ram_settle — call it after a slot was emptied. zram gives the pages back at the next journal commit, so without this
# the next reading of MemAvailable still counts them.
ram_settle() { sync -f -- "$RAM_POOL" 2>/dev/null || true; }

# ram_tier_admit <who> — the mount, then the floor, for a NAMED slot, which has no budget. An unnamed lease checks the
# floor in ram_pool_fits, so that idle slots are emptied before it is refused.
ram_tier_admit() { ram_tier_check_mount "$1" && ram_tier_check_floor "$1"; }

# THE POOL BUDGET. The RAM slots share one filesystem and one RAM cap, and two of them can build at
# the same time, so a lease is admitted against what EVERY held RAM slot still has to write, not
# against its own tree alone (spec 2 and 4.d). For each held slot i, this lease included:
#     need_i = max(GROWTH, COLD - size_i)      (size_i is `du -sm`, which rounds UP)
# and the lease fits when all three budgets cover the sum:
#     logical: df free MiB                       >= sum
#     RAM:     (mm_stat field 4 - field 3) in MiB >= sum * 10 / 22      (the revisit ratio 2.2)
#     machine: MemAvailable - sum * 10 / 22         >= RAM_MEM_FLOOR_MB
# "Held" means `flock -n` on the other slot's lock fails. The caller takes its own lock BEFORE
# asking, so two leases that start together each count the other one. An idle slot is not counted:
# ram_pool_make_room may empty it, and a slot it leaves alone is idle and can be taken.

# ram_slot_need_mb <tree> — print max(RAM_GROWTH_MB, RAM_COLD_MB - size of <tree> in MiB); a tree
# that is missing has size 0.
ram_slot_need_mb() {
    local size need
    size="$(du -sm "$1" 2>/dev/null | cut -f1)"
    [[ "$size" =~ ^[0-9]+$ ]] || size=0
    need=$((RAM_COLD_MB - size))
    [ "$need" -ge "$RAM_GROWTH_MB" ] || need="$RAM_GROWTH_MB"
    echo "$need"
}

# ram_pool_fits <who> — call it holding the lease (SLOT and SLOT_DIR set by lease_ram_target, after
# the lessee evictions, which change the own slot's size). Returns 0 when all budgets cover the sum
# of need over the own slot and every other RAM slot whose lock is held; 1 when one of them does
# not, with RAM_SKIP naming the budgets and the sums; 2, with RAM_SKIP, when df, mm_stat or MemAvailable cannot
# be read, so the caller can tell "short" (empty slots) from "unknown" (empty nothing).
ram_pool_fits_measure() {
    local who="$1" n lock fd rc sum held=1 free used cap left ram_need own_need own_size need_n others="" avail
    RAM_FITS_FIGURES=""
    sum="$(ram_slot_need_mb "$SLOT_DIR")"
    own_need="$sum"
    own_size="$(du -sm "$SLOT_DIR" 2>/dev/null | cut -f1)"
    for ((n = 0; n < RAM_SLOTS; n++)); do
        [ "$n" -ne "$SLOT" ] || continue
        lock="$RAM_POOL/slot-$n.lock"
        [ -e "$lock" ] || continue          # never create a lock file to look at it
        exec {fd}>"$lock" || continue
        if flock -n "$fd"; then rc=0; else rc=$?; fi
        exec {fd}>&-
        [ "$rc" -eq 1 ] || continue         # taken (idle) or not testable: not counted
        need_n="$(ram_slot_need_mb "$RAM_POOL/slot-$n")"
        sum=$((sum + need_n)); held=$((held + 1))
        others="$others${others:+,}$n:$(du -sm "$RAM_POOL/slot-$n" 2>/dev/null | cut -f1):$need_n"
    done
    free="$(df -Pm -- "$RAM_POOL" 2>/dev/null | awk 'NR == 2 { print $4; exit }')"
    used="$(ram_mmstat_field 3)"; cap="$(ram_mmstat_field 4)"
    if ! [[ "$free" =~ ^[0-9]{1,15}$ ]]; then
        RAM_SKIP="$who: RAM tier skipped: cannot read the free space of $RAM_POOL from df (CODESCOUT_GATE_RAM_POOL)"
        return 2
    fi
    if ! [[ "$used" =~ ^[0-9]{1,15}$ && "$cap" =~ ^[0-9]{1,15}$ ]]; then
        RAM_SKIP="$who: RAM tier skipped: cannot read mem_used_total and mem_limit from $RAM_MMSTAT (CODESCOUT_GATE_RAM_POOL)"
        return 2
    fi
    avail="$(ram_mem_available_mb)"
    if ! [[ "$avail" =~ ^[0-9]+$ ]]; then
        RAM_SKIP="$who: RAM tier skipped: cannot read MemAvailable from ${CODESCOUT_GATE_RAM_MEMINFO:-/proc/meminfo}"
        return 2
    fi
    left=$(((cap - used) / 1048576))
    ram_need=$(((sum * 10 + 21) / 22))
    RAM_FITS_FIGURES="own_mb=$own_size own_need_mb=$own_need others=$others held=$held free_mb=$free left_mb=$left sum_mb=$sum ram_need_mb=$ram_need avail_mb=$avail"
    if [ "$avail" -lt "$RAM_MEM_FLOOR_MB" ]; then
        RAM_SKIP="$who: RAM tier skipped: MemAvailable ${avail}M is below the ${RAM_MEM_FLOOR_MB}M floor (CODESCOUT_GATE_RAM_MEM_FLOOR_MB)"
        return 1
    fi
    if [ $((avail - ram_need)) -lt "$RAM_MEM_FLOOR_MB" ]; then
        RAM_SKIP="$who: RAM tier skipped: MemAvailable ${avail}M less the ${ram_need}M that $held held RAM slot(s) may still take is below the ${RAM_MEM_FLOOR_MB}M floor (CODESCOUT_GATE_RAM_MEM_FLOOR_MB)"
        return 1
    fi
    if [ "$free" -ge "$sum" ] && [ $((left * 22)) -ge $((sum * 10)) ]; then
        RAM_SKIP=""
        return 0
    fi
    RAM_SKIP="$who: RAM tier skipped: the pool budget does not cover the $held held RAM slot(s): logical (df) ${free}M free, ${sum}M needed; RAM (mm_stat) ${left}M left, ${ram_need}M needed (CODESCOUT_GATE_RAM_GROWTH_MB, CODESCOUT_GATE_RAM_COLD_MB)"
    return 1
}

# ram_pool_fits <who> — ram_pool_fits_measure's verdict, plus one `admit` line in the pool log with what the test saw:
# the own slot's size and need, each other held slot as slot:size_mb:need_mb, df free, mm_stat left, the sum it needed.
ram_pool_fits() {
    local who="$1" rc=0 verdict
    ram_pool_fits_measure "$who" || rc=$?
    case "$rc" in 0) verdict=admitted ;; 1) verdict=refused ;; *) verdict=unknown ;; esac
    # The figures hold no space, so they split into one word each.
    # shellcheck disable=SC2086
    gate_pool_event admit who="$who" slot="${SLOT:-}" verdict="$verdict" ${RAM_FITS_FIGURES:-} reason="${RAM_SKIP:-}"
    return "$rc"
}

# ram_slot_ceiling <who> — call it holding the lease, for an UNNAMED lease only. A slot over RAM_CEILING_MB loses its
# incremental state, as in slot_tend, and is emptied when it is still over, so this run builds cold and the admission test that follows sees the small slot. Cargo never deletes
# the outputs of a superseded build, and a source change re-links every integration test: a warm slot then grows 8 to
# 11 GB in one run (pool log, 2026-11-21 and 22: slot-0 reached 30 GB, the 44 GB pool filled to 0 MB free, and a lane
# died of ENOSPC; bug 1a6ad4aa9d098477). The disk path has this bound in slot_tend; the RAM path had none, and
# CODESCOUT_SLOT_CEILING_MB (49152) is above the whole RAM pool. A cold RAM run costs about 2.5 minutes more than a warm one.
ram_slot_ceiling() {
    local who="$1" size
    size="$(du -sm "$SLOT_DIR" 2>/dev/null | cut -f1)"
    [[ "$size" =~ ^[0-9]+$ ]] || return 0
    [ "$size" -gt "$RAM_CEILING_MB" ] || return 0
    slot_drop_incremental "$who" "$SLOT_DIR" "the slot is ${size}M, over the ${RAM_CEILING_MB}M ceiling (CODESCOUT_GATE_RAM_CEILING_MB)"
    size="$(du -sm "$SLOT_DIR" 2>/dev/null | cut -f1)"
    [[ "$size" =~ ^[0-9]+$ ]] || return 0
    [ "$size" -gt "$RAM_CEILING_MB" ] || return 0
    echo "$who: $SLOT_DIR is ${size}M, over the ${RAM_CEILING_MB}M ceiling (CODESCOUT_GATE_RAM_CEILING_MB); emptying it, so this run builds cold" >&2
    gate_pool_event ceiling who="$who" slot="${SLOT:-}" size_mb="$size" ceiling_mb="$RAM_CEILING_MB"
    rm -rf -- "$SLOT_DIR"
}

# ram_pool_make_room <who> — empty idle RAM slots until ram_pool_fits holds, the slot leased longest
# ago first (the oldest mtime of <slot>/.codescout-lessee, none counting as the oldest, ties by slot
# number). Idle means `flock -n` on the slot's lock succeeds, and the lock is held across the
# `rm -rf`; the lock file stays. The own slot is never a candidate (its lock is ours, and it is
# skipped by number as well): the lease would only trade a warm slot for a cold build. Returns 0 when
# the pool fits, 1 when no idle slot is left or the budgets cannot be read; RAM_SKIP is then the last
# ram_pool_fits verdict.
ram_pool_make_room() {
    local who="$1" m n dir fd rc when
    while read -r m n; do
        [ -n "$n" ] || continue
        dir="$RAM_POOL/slot-$n"
        exec {fd}>"$dir.lock" || continue
        if flock -n "$fd"; then
            # A slot that was never stamped reads mtime 0, which `date` would print as 1970.
            if [ "$m" -gt 0 ] 2>/dev/null; then when="last leased $(date -d "@$m" '+%F %T' 2>/dev/null || echo unknown)"
            else when="never stamped"; fi
            echo "$who: emptying idle RAM slot-$n ($when) to make room in the pool" >&2
            gate_pool_event make_room who="$who" slot="$n" size_mb="$(du -sm "$dir" 2>/dev/null | cut -f1)" idle="$when" for_slot="${SLOT:-}"
            rm -rf -- "$dir"
            exec {fd}>&-
            ram_settle
            rc=0; ram_pool_fits "$who" || rc=$?
            [ "$rc" -ne 0 ] || return 0
            [ "$rc" -eq 1 ] || return 1
        else
            exec {fd}>&-
        fi
    done < <(ram_slots_by_age "$SLOT")
    return 1
}

# slot_is_profile <dir> — true for a directory that has a mark of a cargo profile. The lock file is in both layouts
# that slot_evict_foreign_members knows.
slot_is_profile() {
    [ -d "$1" ] && [ ! -L "$1" ] || return 1
    [ -d "$1/.fingerprint" ] || [ -e "$1/.cargo-lock" ]
}

# slot_profiles <tree> — print each profile directory of <tree>: `<profile>` and `<triple>/<profile>`. `debug` and
# `release` at the top need no mark, for a layout that has neither; one level down the name may be anybody's.
slot_profiles() {
    local d e
    for d in "$1"/*/; do
        d="${d%/}"
        [ ! -L "$d" ] || continue
        if [ "${d##*/}" = debug ] || [ "${d##*/}" = release ] || slot_is_profile "$d"; then printf '%s\n' "$d"; continue; fi
        for e in "$d"/*/; do ! slot_is_profile "${e%/}" || printf '%s\n' "${e%/}"; done
    done
}

# slot_dep_shared <dep-info file> <cargo-home> — whose unit a dep-info file describes, by its FIRST source: 0 for a
# registry or git dependency (under <cargo-home>), 1 for any other crate, 2 when the file names no source.
slot_dep_shared() {
    local line="" src
    { IFS= read -r line < "$1"; } 2>/dev/null || [ -n "$line" ] || return 2
    case "$line" in *".d: "*) ;; *) return 2 ;; esac
    # The test below is a prefix test, so the first source decides: no need to cut it.
    src="${line#*.d: }"
    [ -n "$src" ] || return 2
    # An empty <cargo-home> would make the pattern `/*`, which matches every path.
    [ -n "$2" ] || return 1
    case "$src" in "$2"/*) return 0 ;; esac
    return 1
}

# slot_evict_foreign_build_scripts <who> <tree> <checkout> <cargo-home>
# Call it holding a lease. Removes each compiled build script in <tree> whose recorded
# CARGO_MANIFEST_DIR is neither inside <checkout> nor inside <cargo-home>, so cargo
# compiles that script again for the lessee. Nothing is removed when <checkout> is empty:
# the pattern `/*` then matches every absolute path. That is relied on, not guarded: a
# `return` ahead of it would refuse exactly what the pattern already skips, so no test could
# tell it from its absence. The direct call in tests/gate-slot.sh case L pins the behaviour.
#
# WHY THIS IS NOT SIZE OR COUNT. Cargo keeps no checkout path in a path package's hash, so
# checkouts share one compiled build script per feature set, and it calls that script fresh
# when the lessee's build.rs is no newer than the compiled copy. It never reads the
# `# env-dep:CARGO_MANIFEST_DIR=` line rustc wrote into the script's dep-info, which is
# where an `env!`-baked path lives. Measured with two throwaway crates in one target dir:
# the second printed the first's marker (bug f1162428494d0ad1). That line is the only owner
# field a slot carries, and nothing compared it with the lessee until this.
#
# TWO EXEMPTIONS, BOTH NEEDED. A path under <cargo-home> is a registry or git dependency,
# which is meant to be shared (libsqlite3-sys, measured in all three slots), and removing it
# would recompile C on every lease. A path under <checkout> is the lessee's own, workspace
# members included. The test is `<dir>/` against `<checkout>/*`, with the slash, because a
# bare prefix would call `<checkout>.worktrees/x` the lessee's own: that sibling shape is
# exactly what the pool held when this was written.
#
# SCOPE. It catches the `env!` form only, which is the one cross-checkout hazard observed.
# A script that bakes a path some other way records nothing here, and stays shared.
slot_evict_foreign_build_scripts() {
    local who="$1" tree="$2" checkout="$3" cargo_home="$4" prof dep line manifest unit
    local -a deps=()
    # The file is named after the script's source: build_script_main for build/main.rs. The whole unit goes, so both
    # globs name a directory that holds one unit: `build/<pkg>-<hash>/`, and `build/<pkg>/<hash>/out/` since cargo 1.101.
    while IFS= read -r prof; do
        for dep in "$prof"/build/*/build_script_*.d "$prof"/build/*/*/out/build_script_*.d; do
            [ ! -r "$dep" ] || deps+=("$dep")
        done
    done < <(slot_profiles "$tree")
    [ "${#deps[@]}" -gt 0 ] || return 0
    while IFS= read -r line; do
        dep="${line%%:# env-dep:*}"
        manifest="${line#*:# env-dep:CARGO_MANIFEST_DIR=}"
        case "$manifest/" in "$checkout"/*) continue ;; esac
        # An empty <cargo-home> would make the pattern `/*`, which matches every path.
        if [ -n "$cargo_home" ]; then
            case "$manifest/" in "$cargo_home"/*) continue ;; esac
        fi
        unit="${dep%/*}"; unit="${unit%/out}"
        echo "$who: evicting $unit: its build script was compiled for $manifest, not for $checkout" >&2
        rm -rf -- "$unit"
    done < <(printf '%s\0' "${deps[@]}" | xargs -0 grep -H -m1 '^# env-dep:CARGO_MANIFEST_DIR=' -- 2>/dev/null)
}

# slot_evict_foreign_members <who> <tree> <checkout> <cargo-home>
# Call it holding a lease. When <tree> was last leased for a different checkout than
# <checkout> (or for none on record), removes every compiled unit of a WORKSPACE crate from
# what cargo trusts, so cargo compiles the lessee's own crates again, then records
# <checkout> as the lessee. With an empty <checkout> (not a git tree, or git refused) it
# removes the record instead and evicts nothing: nobody can be named as the lessee, and a
# stale record would let this lease write units its previous owner then trusts.
#
# WHY. Cargo hashes a workspace member by its path RELATIVE to the workspace root, so two
# checkouts of one repository name the same unit `codescout-embed-<hash>` and share one
# fingerprint, and it calls that fingerprint fresh when no source file in the CURRENT
# checkout is newer than the dep-info the OTHER checkout's build wrote. A checkout whose
# files are older than the slot's last build is therefore handed the other checkout's
# compiled crate, whatever its source says. Measured 2026-10-17 with two toy workspaces in
# one target dir, tree B older than A's build and its member `emb` gaining `pub mod ceiling`:
# `cargo test --no-run` printed `Compiling emb` and then `E0432 unresolved import
# emb::ceiling`, because only one unit of `emb` was dirty (its lib-test unit was new) and
# the binary linked the other checkout's stale lib unit. That is the 2026-10-16 failure in
# a gate slot, line for line. A tree whose members are all skipped instead prints
# `Finished` and runs the other checkout's code. `slot_evict_foreign_build_scripts` closes
# the same hole for the `env!`-baked path of a compiled build script only.
#
# WHAT IS EVICTED, in each profile directory (slot_profiles): every unit that is not PROVEN to be a registry or git
# dependency. The proof is its dep-info: a workspace member lists relative sources, a path dependency outside the
# workspace absolute ones, and a registry or git dependency absolute ones under <cargo-home>, which is kept because it
# is meant to be shared and recompiling C would cost minutes. Removing a fingerprint is what makes cargo call the unit
# dirty, and a dirty unit dirties everything that depends on it. Cargo has two layouts, and a slot holds both after
# the pin moves:
#   Before 1.101: `.fingerprint/<package>-<hash>`, and the dep-info in `deps/<crate>-<hash>.d`, the same hash.
#      A build script has its dep-info in `build/<package>-<hash>/` and its run has none (the run unit's fingerprint
#      records only package-relative paths), so both go by the package NAME, when any unit of that name is foreign. The
#      script's own dep-info counts too: a member whose build failed, or that only rustdoc saw, has no other. The matching `build/<package>-<hash>`
#      goes too, because the run unit's OUT_DIR holds files such as `include_str!`-ed copies of the other checkout's
#      sources. Measured 2026-10-17: a build.rs copying a file of its own tree into OUT_DIR printed the other tree's
#      marker without it. An example has its dep-info in `examples/`, and rustdoc writes none: both go.
#   From 1.101: `build/<package>/<hash>/` holds the whole unit: `fingerprint/`, `out/` (the dep-info, whose name has no
#      hash for a binary or a build script) and, for a build script's run, `run/`. A run's `out/` is its OUT_DIR, so a
#      `.d` file there is some C compiler's. A package goes or stays whole: that covers its build script and its docs.
#      Read off trees of cargo 1.101.0 on 2026-12-30, when the code knew the first layout only: it found no unit, said
#      nothing, and the second checkout ran the first one's binary.
#   Any other directory of a profile is a layout that nobody has read yet. It goes, with a line that names it: a cold
#   build costs minutes, another checkout's binary a false verdict. Teach this function the layout when you see it.
#
# THE OWNER FIELD. Cargo records no checkout, so the lessee is stamped in
# `<tree>/.codescout-lessee`, AFTER the eviction: a run interrupted part-way leaves the old
# stamp, and the next lease evicts again. Same checkout, same stamp, nothing evicted: an
# edit there bumps an mtime, so cargo's own rule is sound inside one checkout. A tree with no
# stamp (every slot that predates this) is treated as foreign once. The stamp is compared
# whole, never as a prefix: a worktree nested under the stamped checkout is another lessee.
#
# LIMIT. At the lease, the lessee is the git toplevel of the CWD of the leasing command. A cargo that the leased
# command starts later, in another checkout or for another `--manifest-path`, goes through scripts/slot-bin/cargo and
# slot_cargo_enter below, which call this again. Not seen: a cargo started by its absolute path or under a PATH that
# the command rebuilt, one that a test or a build script starts, one that reaches the slot by `--target-dir` or in a
# subdirectory of it, and one that is sent elsewhere by `-C`. Units that a later cargo keeps outside the profile
# directories, or in a separate `build.build-dir`, are not seen either. `cargo run <arg> --manifest-path <path>`, where the path
# is the program's own argument, stamps the wrong checkout. A tree outside git evicts nothing, and two workspaces in
# one checkout with equal package names are one owner. A cargo in a PID namespace of its own evicts as any
# other, but neither side can see whether the other one's pid still runs, so two checkouts at the same time are not
# refused there. One lease per checkout stays the rule.
#
# COST. One lease that changes lessee reads the dep-info of every unit and removes the
# workspace ones, with no per-unit `find` or fork: 0.37 s on a copy of a real slot of 1078 units (2026-12-30). The next build compiles the workspace crates, not the
# registry dependencies.
slot_evict_foreign_members() {
    local who="$1" tree="$2" checkout="$3" cargo_home="$4" stamp owner="" n=0
    local prof dep rc base fp name pkg keep d i
    local -A origin pkgs
    local -a doomed units unknown=()
    stamp="$tree/.codescout-lessee"
    [ -n "$checkout" ] || { rm -f -- "$stamp"; return 0; }
    [ -r "$stamp" ] && IFS= read -r owner < "$stamp"
    if [ "$owner" != "$checkout" ]; then
        while IFS= read -r prof; do
            origin=(); pkgs=(); doomed=()
            # Cargo before 1.101.
            for dep in "$prof"/deps/*.d; do
                [ -r "$dep" ] || continue
                base="${dep##*/}"; base="${base%.d}"
                rc=0; slot_dep_shared "$dep" "$cargo_home" || rc=$?
                case "$rc" in 0) origin["${base##*-}"]=shared ;; 1) origin["${base##*-}"]=foreign ;; esac
            done
            for dep in "$prof"/build/*/build_script_*.d; do
                [ -r "$dep" ] || continue
                rc=0; slot_dep_shared "$dep" "$cargo_home" || rc=$?
                name="${dep%/*}"; name="${name##*/}"
                [ "$rc" -ne 1 ] || pkgs["${name%-*}"]=1
            done
            for fp in "$prof"/.fingerprint/*/; do
                [ -d "$fp" ] || continue
                fp="${fp%/}"; name="${fp##*/}"
                case "${origin["${name##*-}"]:-}" in
                    shared) continue ;;
                    foreign) pkgs["${name%-*}"]=1 ;;
                    *) ! compgen -G "$fp/*build-script-*" >/dev/null || continue ;; # the next loop has these
                esac
                doomed+=("$fp"); n=$((n + 1))
            done
            for fp in "$prof"/.fingerprint/*/; do
                fp="${fp%/}"; name="${fp##*/}"
                [ -n "${pkgs["${name%-*}"]:-}" ] || continue
                compgen -G "$fp/*build-script-*" >/dev/null || continue
                doomed+=("$fp" "$prof/build/$name"); n=$((n + 1))
            done
            # Cargo from 1.101. A directory that `.fingerprint` names too is a unit of the old layout.
            for pkg in "$prof"/build/*/; do
                pkg="${pkg%/}"
                [ -d "$pkg" ] && [ ! -d "$prof/.fingerprint/${pkg##*/}" ] || continue
                keep=0
                for dep in "$pkg"/*/out/*.d; do
                    [ -r "$dep" ] && [ ! -d "${dep%/out/*}/run" ] || continue
                    rc=0; slot_dep_shared "$dep" "$cargo_home" || rc=$?
                    case "$rc" in 0) keep=1 ;; 1) keep=0; break ;; esac
                done
                [ "$keep" -eq 0 ] || continue
                units=("$pkg"/*/); doomed+=("$pkg"); n=$((n + ${#units[@]}))
            done
            for d in "$prof"/*/ "$prof"/.[!.]*/; do
                d="${d%/}"
                [ -d "$d" ] || continue
                case "${d##*/}" in deps|.fingerprint|build|incremental|examples) ;; *) unknown+=("$d") ;; esac
            done
            # In parts: one call with more paths than the kernel takes removes nothing.
            for ((i = 0; i < ${#doomed[@]}; i += 1000)); do rm -rf -- "${doomed[@]:i:1000}"; done
        done < <(slot_profiles "$tree")
        [ "$n" -eq 0 ] || echo "$who: evicted $n compiled units of workspace crates from $tree: it was last leased for ${owner:-no recorded checkout}, not for $checkout" >&2
        if [ "${#unknown[@]}" -gt 0 ]; then
            echo "$who: evicted ${unknown[*]}: slot_evict_foreign_members does not know this part of cargo's target layout, so it cannot tell which checkout compiled it" >&2
            rm -rf -- "${unknown[@]}"
        fi
        slot_drop_incremental "$who" "$tree"
    fi
    mkdir -p "$tree" 2>/dev/null && printf '%s\n' "$checkout" > "$stamp"
}

# ram_slot_is_incr <n> — true when RAM slot <n> is an incremental one (1 to RAM_INCR_SLOTS). False for all of them with
# CODESCOUT_GATE_INCR_SLOT=off, which lease_gate_target has checked.
ram_slot_is_incr() {
    [ "${CODESCOUT_GATE_INCR_SLOT:-on}" != off ] && [ "$1" -ge 1 ] && [ "$1" -le "$RAM_INCR_SLOTS" ]
}

# slots_by_checkout <pool> <n>... — print the slots <n> in the order a `--lib` or by-checkout lease tries them: those last
# leased by this checkout, the newest first (its state is one edit old), then the ones leased longest ago (no stamp counts as the oldest). It only orders: slot_lease
# takes the locks.
slots_by_checkout() {
    local pool="$1" n checkout owner other m; shift
    checkout="$(git rev-parse --show-toplevel 2>/dev/null)" || checkout=""
    for n in "$@"; do
        owner=""; other=1
        { IFS= read -r owner < "$pool/slot-$n/.codescout-lessee"; } 2>/dev/null
        [ -z "$checkout" ] || [ "$owner" != "$checkout" ] || other=0
        m="$(stat -c %Y -- "$pool/slot-$n/.codescout-lessee" 2>/dev/null)" || m=0
        [ "$other" -eq 1 ] || m="-${m:-0}"
        echo "$other ${m:-0} $n"
    done | sort -k1,1n -k2,2n -k3,3n | cut -d' ' -f3 | tr '\n' ' '
}

# ram_slot_order — print the RAM slot numbers that an unnamed lease tries before the lowest free one. With
# SLOT_PREFER_INCR=1: the incremental slots, by checkout (slots_by_checkout). Otherwise the plain slots, so that a clippy or a gate run does not take the
# incremental state of a checkout while a plain slot is free. It only orders: slot_lease takes the locks.
ram_slot_order() {
    local n incr=() plain=()
    for ((n = 0; n < RAM_SLOTS; n++)); do
        if ram_slot_is_incr "$n"; then incr+=("$n"); else plain+=("$n"); fi
    done
    if [ "${SLOT_PREFER_INCR:-0}" = 1 ]; then slots_by_checkout "$RAM_POOL" ${incr[@]+"${incr[@]}"}
    else echo "${plain[*]-}"; fi
}

# lease_ram_target <who> [n] [first] — lease a RAM slot from $RAM_POOL (the caller has loaded the config
# and admitted the tier). With no <n> it takes the lowest free of the RAM_SLOTS slots, and never
# creates a slot or a lock file numbered RAM_SLOTS or higher; with <n> it takes exactly slot-<n>
# (the caller has range-checked it). <first> are tried before slot 0, as in
# slot_lease. Returns 0 with SLOT SLOT_FD SLOT_DIR set, GATE_POOL=$RAM_POOL and GATE_TIER=ram; returns 1, holding nothing, otherwise. The slot's directory is created here:
# the evictor empties a RAM slot and leaves only its lock file, so a free slot may have none.
# It does not tend: the disk ceiling and the high-water bound are disk rules.
# An UNNAMED lease that returns 1 sets RAM_SKIP to the one line that says why (every slot held, or
# a pool directory that cannot be made or written), so the caller's fall to disk is never silent and
# never a raw `mkdir:` / `Permission denied`. A named lease says its own refusal and leaves RAM_SKIP.
lease_ram_target() {
    local who="$1" n="${2:-}" first="${3:-}" rc
    if [ -n "$n" ]; then
        slot_lease "$RAM_POOL" slot- "$who" "$n" || return 1
    else
        # slot_lease's stderr here is the shell's own error text, which the line set below replaces.
        { slot_lease "$RAM_POOL" slot- "$who" "" "$RAM_SLOTS" "$first"; } 2>/dev/null; rc=$?
        case "$rc" in
            0) ;;
            1) RAM_SKIP="$who: RAM tier skipped: all $RAM_SLOTS RAM slots are held (CODESCOUT_GATE_RAM_SLOTS)"
               RAM_BUSY=1; return 1 ;;
            *) if [ ! -d "$RAM_POOL" ]; then
                   RAM_SKIP="$who: RAM tier skipped: cannot create $RAM_POOL; check that its parent directory is writable by this user (CODESCOUT_GATE_RAM_POOL)"
               elif [ ! -w "$RAM_POOL" ]; then
                   RAM_SKIP="$who: RAM tier skipped: $RAM_POOL is not writable by this user (CODESCOUT_GATE_RAM_POOL)"
               else
                   RAM_SKIP="$who: RAM tier skipped: cannot take a slot lock in $RAM_POOL, or flock failed (CODESCOUT_GATE_RAM_POOL)"
               fi
               return 1 ;;
        esac
    fi
    mkdir -p "$SLOT_DIR" 2>/dev/null || {
        exec {SLOT_FD}>&-
        RAM_SKIP="$who: RAM tier skipped: cannot create $SLOT_DIR (CODESCOUT_GATE_RAM_POOL)"
        return 1
    }
    GATE_POOL="$RAM_POOL"; GATE_TIER=ram
}

# gate_rustflags_once — print the rustflags that this checkout's own .cargo/config.toml sets for the host
# target, joined by the unit separator (0x1f) as CARGO_ENCODED_RUSTFLAGS wants them. It prints nothing when
# there are none, when the file has a second source of rustflags ([build] or a cfg() table: then one list
# is not the whole answer), or when python3, rustc or the file is missing.
#
# WHY. Cargo joins the rustflags arrays of every .cargo/config.toml on the way up from the working
# directory. A checkout under another one (<repo>/.worktrees/x) meets its own copy and the parent's, so
# `-C link-arg=-fuse-ld=mold` is on the rustc line twice, and rustflags are part of every unit's hash:
# the main checkout and a nested one share no artifact (experiments E14 to E14d, 2026-11-23; the box
# `adr` entry "The gate sets RUSTFLAGS once ..."). An environment value REPLACES the files' lists. The
# target-specific variable CARGO_TARGET_<TRIPLE>_RUSTFLAGS does not: it adds to them (E14e).
gate_rustflags_once() {
    command -v python3 >/dev/null 2>&1 || return 0
    local top host
    top="$(git rev-parse --show-toplevel 2>/dev/null)" || top="$PWD"
    [ -f "$top/.cargo/config.toml" ] || return 0
    host="$(cd "$top" && rustc -vV 2>/dev/null | sed -n 's/^host: //p')"
    [ -n "$host" ] || return 0
    python3 -I -c '
import sys, tomllib
cfg = tomllib.load(open(sys.argv[1], "rb"))
if cfg.get("build", {}).get("rustflags") is not None:
    sys.exit(0)
tgt = cfg.get("target", {})
if any(k.startswith("cfg(") and isinstance(v, dict) and "rustflags" in v for k, v in tgt.items()):
    sys.exit(0)
fl = tgt.get(sys.argv[2], {}).get("rustflags")
if isinstance(fl, str):
    fl = fl.split()
if isinstance(fl, list) and all(isinstance(x, str) for x in fl):
    sys.stdout.write("\x1f".join(fl))
' "$top/.cargo/config.toml" "$host" 2>/dev/null || return 0
}

# gate_rustflags_apply <who> — export CARGO_ENCODED_RUSTFLAGS from gate_rustflags_once, and the marker
# CODESCOUT_GATE_RUSTFLAGS_SET (scripts/build-windows.sh drops both: the flags are for the Linux host).
# The caller's own RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS wins, even an empty one.
# CODESCOUT_GATE_RUSTFLAGS=off keeps the config files' own merge.
gate_rustflags_apply() {
    local who="$1" flags
    [ "${CODESCOUT_GATE_RUSTFLAGS:-}" != off ] || return 0
    [ -z "${RUSTFLAGS+x}${CARGO_ENCODED_RUSTFLAGS+x}" ] || return 0
    flags="$(gate_rustflags_once)"
    [ -n "$flags" ] || return 0
    export CARGO_ENCODED_RUSTFLAGS="$flags" CODESCOUT_GATE_RUSTFLAGS_SET=1
    echo "$who: CARGO_ENCODED_RUSTFLAGS is set once from .cargo/config.toml, so a checkout under another one builds the same artifact hashes as the main checkout (CODESCOUT_GATE_RUSTFLAGS=off keeps the merge of the config files)" >&2
}

# disk_budget_admit <who> <pool> — admit the disk lease that is held now (SLOT, SLOT_FD) against the pool
# budget. In MiB: committed = the size of every slot of the pool + for each HELD slot (the new lease
# included) max(0, COLD - its size), the growth a cold build still owes. It fits when committed <=
# CODESCOUT_GATE_DISK_BUDGET_MB (default 131072); COLD is CODESCOUT_GATE_DISK_COLD_MB (default 12288). It is what a slot is expected to reach, not the most it
# may reach: since 2026-12-24 95 of 100 runs peaked under 10400 MiB and the largest run in the log at 13935, and MIN_FREE
# below holds the difference. At 16384 it was the figure that made runs wait: 57 waits for this budget (6.1 h, pool log
# to 2026-12-26), of which 54 fit at 12288.
# It must also fit the disk: committed <= the size of every slot + the free space of the pool's filesystem
# (df) - CODESCOUT_GATE_DISK_MIN_FREE_MB (default 20480; 0 turns this rule off, and a df that fails leaves it off).
# 15 Dec 2026: the pool reached 67 GB on a disk that was 91% full, and the budget looked at the pool only.
# 25 Nov 2026: four held slots grew 26 to 99 GiB in 34 minutes, and no rule looked at the other leases.
# When it does not fit, FREE slots other than the new one are emptied, largest first, each under its own
# lock and whatever its age or number, until it fits. A held slot is never touched. BUDGET=0 turns the rule
# off. Returns 0 admitted, 1 over budget, 2 a setting that is not a whole number (says so on stderr). Over budget it says
# nothing: it sets DISK_REFUSAL_MSG (the text), DISK_REFUSAL_EVT (the pool-log fields) and DISK_PEERS (the held slots
# other than the new one), and lease_gate_target decides whether to wait (a peer that ends frees budget) or to refuse.
disk_budget_admit() {
    local who="$1" pool="$2" budget="${CODESCOUT_GATE_DISK_BUDGET_MB:-131072}" cold="${CODESCOUT_GATE_DISK_COLD_MB:-12288}"
    local min_free="${CODESCOUT_GATE_DISK_MIN_FREE_MB:-20480}" sizes=0 disk_free limit
    local pair name val lock n fd dir size committed=0 held=0 free=""
    for pair in "CODESCOUT_GATE_DISK_BUDGET_MB:$budget" "CODESCOUT_GATE_DISK_COLD_MB:$cold" "CODESCOUT_GATE_DISK_MIN_FREE_MB:$min_free"; do
        name="${pair%%:*}"; val="${pair#*:}"
        case "$val" in ''|*[!0-9]*|[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]*)
            echo "$who: $name must be a whole number of MiB with at most 12 digits, got '$val'; nothing was run" >&2
            return 2 ;;
        esac
    done
    budget=$((10#$budget)); cold=$((10#$cold)); min_free=$((10#$min_free))
    [ "$budget" -gt 0 ] || return 0
    for lock in "$pool/slot-"[0-9]*.lock; do
        [ -e "$lock" ] || continue
        n="${lock##*/slot-}"; n="${n%.lock}"; dir="$pool/slot-$n"
        size=0; [ ! -d "$dir" ] || size=$(du -sm "$dir" 2>/dev/null | cut -f1)
        size="${size:-0}"; committed=$((committed + size)); sizes=$((sizes + size))
        if [ "$n" = "$SLOT" ]; then :
        else
            exec {fd}>"$lock" || continue
            if flock -n "$fd"; then exec {fd}>&-; [ ! -d "$dir" ] || free="$free$size:$n"$'\n'; continue; fi
            exec {fd}>&-
        fi
        held=$((held + 1))
        [ "$size" -ge "$cold" ] || committed=$((committed + cold - size))
    done
    # The disk's own free space bounds the pool too: what the pool owes must leave <min_free> free. Emptying a free
    # slot gives its space back, so the limit is the same before and after, and only `committed` falls. A df that
    # cannot be read leaves the rule off, as a budget of 0 does.
    if [ "$min_free" -gt 0 ]; then
        disk_free="$(df -Pm -- "$pool" 2>/dev/null | awk 'NR == 2 { print $4; exit }')"
        if [[ "$disk_free" =~ ^[0-9]{1,15}$ ]]; then
            limit=$((sizes + disk_free - min_free))
            [ "$limit" -ge "$budget" ] || budget=$limit
        fi
    fi
    if [ "$committed" -gt "$budget" ]; then
        while IFS=: read -r size n; do
            [ -n "$n" ] || continue
            [ "$committed" -gt "$budget" ] || break
            exec {fd}>"$pool/slot-$n.lock" || continue
            if flock -n "$fd"; then
                echo "$who: the disk pool is over its budget; reclaimed free slot slot-$n (${size}M) (CODESCOUT_GATE_DISK_BUDGET_MB)" >&2
                slot_remove_dir "$pool/slot-$n"
                committed=$((committed - size))
            fi
            exec {fd}>&-
        done < <(printf '%s' "$free" | sort -t: -k1,1nr)
    fi
    [ "$committed" -gt "$budget" ] || return 0
    DISK_PEERS=$((held - 1))
    DISK_REFUSAL_MSG="$who: the disk pool needs ${committed}M (slot sizes, and the growth $held held slot(s) still owe at ${cold}M per cold build), over the ${budget}M limit (the budget CODESCOUT_GATE_DISK_BUDGET_MB, or the disk's free space less CODESCOUT_GATE_DISK_MIN_FREE_MB; CODESCOUT_GATE_DISK_COLD_MB); no free slot is left to empty; nothing was run"
    DISK_REFUSAL_EVT=(who="$who" committed_mb="$committed" budget_mb="$budget" held="$held")
    return 1
}

# mem_floor_wait <who> — before any lease, wait while MemAvailable is under CODESCOUT_GATE_MEM_FLOOR_MB (default 6144;
# 0 turns the rule off), polling every CODESCOUT_GATE_MEM_POLL_S seconds (default 10) for at most
# CODESCOUT_GATE_MEM_WAIT_S (default 1800; 0 refuses at once). An OOM killer stops a compile first (this machine's
# earlyoom: --prefer rustc|cargo|clippy-driver), and cargo then says only "terminated by signal 15": on 2026-12-21 a
# with-slot.sh rustc that started with 2 GiB available was stopped at 1.7 GiB RSS. A rustc of this crate was measured
# at 6.4 GB RSS. The wait comes before a slot is taken, so a waiting run holds nothing. A meminfo that cannot be read
# (CODESCOUT_GATE_RAM_MEMINFO, default /proc/meminfo) leaves the rule off, as a df that fails does. Returns 0 to go on,
# 2 with "nothing was run" when the wait ends under the floor or a setting is not a whole number.
mem_floor_wait() {
    local who="$1" floor="${CODESCOUT_GATE_MEM_FLOOR_MB:-6144}" max="${CODESCOUT_GATE_MEM_WAIT_S:-1800}"
    local poll="${CODESCOUT_GATE_MEM_POLL_S:-10}" pair name val avail waited=0
    for pair in "CODESCOUT_GATE_MEM_FLOOR_MB:$floor" "CODESCOUT_GATE_MEM_WAIT_S:$max" "CODESCOUT_GATE_MEM_POLL_S:$poll"; do
        name="${pair%%:*}"; val="${pair#*:}"
        case "$val" in ''|*[!0-9]*|[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]*)
            echo "$who: $name must be a whole number with at most 9 digits, got '$val'; nothing was run" >&2
            return 2 ;;
        esac
    done
    floor=$((10#$floor)); max=$((10#$max)); poll=$((10#$poll))
    [ "$floor" -gt 0 ] || return 0
    [ "$poll" -gt 0 ] || poll=1
    avail="$(ram_mem_available_mb)"
    [[ "$avail" =~ ^[0-9]+$ ]] && [ "$avail" -lt "$floor" ] || return 0
    echo "$who: MemAvailable ${avail}M is below the ${floor}M floor (CODESCOUT_GATE_MEM_FLOOR_MB), and an OOM killer stops a compile first; waiting up to ${max}s for memory (CODESCOUT_GATE_MEM_WAIT_S), no slot held" >&2
    while [ "$waited" -lt "$max" ]; do
        sleep "$poll"; waited=$((waited + poll))
        avail="$(ram_mem_available_mb)"
        if ! [[ "$avail" =~ ^[0-9]+$ ]] || [ "$avail" -ge "$floor" ]; then
            echo "$who: MemAvailable ${avail:-?}M after ${waited}s; going on" >&2
            gate_pool_event mem_waited who="$who" waited_s="$waited" avail_mb="${avail:-}" floor_mb="$floor"
            return 0
        fi
    done
    echo "$who: MemAvailable ${avail}M is still below the ${floor}M floor after ${waited}s; nothing was run. Run again when other builds end, or lower CODESCOUT_GATE_MEM_FLOOR_MB" >&2
    gate_pool_event mem_refused who="$who" avail_mb="$avail" floor_mb="$floor" waited_s="$waited"
    return 2
}

# pool_wait_load <who> — read CODESCOUT_GATE_POOL_WAIT_S (default 1800; 0 refuses at once) and
# CODESCOUT_GATE_POOL_POLL_S (default 10) into POOL_WAIT_S and POOL_POLL_S. Returns 2, "nothing was run", for a value
# that is not a whole number with at most 9 digits. It is the wait of lease_gate_target for a free disk slot, as
# mem_floor_wait is its wait for memory: a waiting run holds no slot.
pool_wait_load() {
    local who="$1" pair name val
    POOL_WAIT_S="${CODESCOUT_GATE_POOL_WAIT_S:-1800}"; POOL_POLL_S="${CODESCOUT_GATE_POOL_POLL_S:-10}"
    for pair in "CODESCOUT_GATE_POOL_WAIT_S:$POOL_WAIT_S" "CODESCOUT_GATE_POOL_POLL_S:$POOL_POLL_S"; do
        name="${pair%%:*}"; val="${pair#*:}"
        case "$val" in ''|*[!0-9]*|[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]*)
            echo "$who: $name must be a whole number with at most 9 digits, got '$val'; nothing was run" >&2
            return 2 ;;
        esac
    done
    POOL_WAIT_S=$((10#$POOL_WAIT_S)); POOL_POLL_S=$((10#$POOL_POLL_S))
    [ "$POOL_POLL_S" -gt 0 ] || POOL_POLL_S=1
    return 0
}

# _GATE_TURN_TICKET / _GATE_TURN_TICKET_FD / _GATE_TURN_SLEEP_PID / _GATE_TURN_CALLER_EXIT —
# process-local state held only while gate_turn_take is waiting in `<pool>/turn-queue/`.
# Cleared and closed before gate_turn_take returns.
_GATE_TURN_TICKET=""
_GATE_TURN_TICKET_FD=""
_GATE_TURN_SLEEP_PID=""
_GATE_TURN_CALLER_EXIT=""

_gate_turn_set_rc() { return "$1"; }

_gate_turn_cleanup_ticket() {
    if [ -n "${_GATE_TURN_SLEEP_PID:-}" ]; then
        kill "$_GATE_TURN_SLEEP_PID" 2>/dev/null || true
        _GATE_TURN_SLEEP_PID=""
    fi
    # Unlink BEFORE closing the ticket fd so no peer can observe an unlocked file on disk
    # while we are already tearing it down.
    if [ -n "${_GATE_TURN_TICKET:-}" ]; then
        rm -f -- "$_GATE_TURN_TICKET" 2>/dev/null || true
        _GATE_TURN_TICKET=""
    fi
    if [ -n "${_GATE_TURN_TICKET_FD:-}" ]; then
        { exec {_GATE_TURN_TICKET_FD}>&-; } 2>/dev/null || true
        _GATE_TURN_TICKET_FD=""
    fi
}

_gate_turn_trap_cmd() {
    local line="$1"
    [ -n "$line" ] || return 0
    line="${line#trap -- }"
    line="${line% *}"
    eval "printf '%s' $line"
}

_gate_turn_install_traps() {
    local old_exit="$1" old_int="$2" old_term="$3" old_hup="$4" sig old cmd
    _GATE_TURN_CALLER_EXIT=""
    if [ -z "$old_exit" ]; then
        trap '_gate_turn_cleanup_ticket' EXIT
    else
        cmd=$(_gate_turn_trap_cmd "$old_exit")
        if [ -n "$cmd" ]; then
            _GATE_TURN_CALLER_EXIT="$cmd"
            # Preserve $? across cleanup even under `set -e`: `_gate_turn_set_rc || eval`
            # suppresses errexit on the non-zero return while setting $? for the caller's EXIT trap.
            trap '_gt_exit_rc=$?; _gate_turn_cleanup_ticket; if [ "$_gt_exit_rc" -eq 0 ]; then true && eval "$_GATE_TURN_CALLER_EXIT"; else _gate_turn_set_rc "$_gt_exit_rc" || eval "$_GATE_TURN_CALLER_EXIT"; fi' EXIT
        fi
    fi
    # Only install signal traps when the caller has the default disposition (no trap).
    # A caller-installed INT/TERM/HUP trap is left untouched: if it exits, the wrapped EXIT trap
    # above cleans up our ticket; if it returns, our ticket stays live and the wait loop resumes.
    for sig in INT TERM HUP; do
        case "$sig" in
            INT)  old="$old_int" ;;
            TERM) old="$old_term" ;;
            HUP)  old="$old_hup" ;;
        esac
        if [ -z "$old" ]; then
            trap "_gate_turn_cleanup_ticket; trap - $sig; kill -$sig \"\${BASHPID:-\$\$}\"" "$sig"
        fi
    done
}

_gate_turn_restore_traps() {
    local old_exit="$1" old_int="$2" old_term="$3" old_hup="$4"
    _GATE_TURN_CALLER_EXIT=""
    eval "${old_exit:-trap - EXIT}"
    eval "${old_int:-trap - INT}"
    eval "${old_term:-trap - TERM}"
    eval "${old_hup:-trap - HUP}"
}

# _gate_turn_ahead <who> <qdir> [my_ticket] — count live, non-stale tickets in <qdir> strictly older
# than <my_ticket> (or all live, non-stale tickets when <my_ticket> is empty).
#   - Unlocked (dead/SIGKILLed) `.ticket` files are pruned under flock.
#   - Locked `.ticket` files whose heartbeat mtime is older than CODESCOUT_GATE_TURN_STALE_S
#     (default 35s; 0 disables) — e.g. a SIGSTOPped waiter — are skipped WITHOUT unlinking so other
#     waiters are not blocked and the stopped waiter keeps its FIFO slot if later resumed via SIGCONT.
#   - Unlocked `.tmp.*` leftovers older than 5s are pruned under flock.
# Sets GATE_TURN_AHEAD. Returns 0 on success, 2 if flock itself fails.
_gate_turn_ahead() {
    local LC_ALL=C
    local who="$1" qdir="$2" my_ticket="${3:-}" f pfd prc now mtime stale_s="${CODESCOUT_GATE_TURN_STALE_S:-35}"
    GATE_TURN_AHEAD=0
    [ -d "$qdir" ] || return 0
    case "$stale_s" in ''|*[!0-9]*) stale_s=35 ;; esac
    now=$(date +%s)
    for f in "$qdir"/*.ticket; do
        [ -e "$f" ] || continue
        if [ -n "$my_ticket" ]; then
            [ "$f" != "$my_ticket" ] || break
            [[ "$f" < "$my_ticket" ]] || break
        fi
        # Open read-only so a ticket unlinked concurrently is never recreated by the probe.
        # Wrap exec in a brace group so 2>/dev/null does not redirect the shell's own stderr.
        { exec {pfd}<"$f"; } 2>/dev/null || continue
        prc=0; flock -n "$pfd" || prc=$?
        if [ "$prc" -eq 0 ]; then
            # Unlocked ticket: owner died (or crashed without cleanup). Unlink while holding the flock.
            rm -f -- "$f" 2>/dev/null || true
            exec {pfd}>&-
            continue
        fi
        exec {pfd}>&-
        if [ "$prc" -ne 1 ]; then
            echo "$who: flock failed with exit $prc; nothing was run" >&2
            return 2
        fi
        # If the owner or another pruner unlinked it as we probed, it is already gone.
        [ -e "$f" ] || continue
        # A locked ticket whose heartbeat has gone stale (e.g. SIGSTOPped waiter) is skipped
        # without unlinking so it does not stall the whole machine.
        if [ "$stale_s" -gt 0 ]; then
            mtime=$(stat -c %Y -- "$f" 2>/dev/null || true)
            if [[ "$mtime" =~ ^[0-9]+$ ]] && [ $((now - mtime)) -gt "$stale_s" ]; then
                continue
            fi
        fi
        GATE_TURN_AHEAD=$((GATE_TURN_AHEAD + 1))
    done
    # Prune abandoned unlocked .tmp.* files left by a process killed before mv.
    for f in "$qdir"/.tmp.*; do
        [ -e "$f" ] || continue
        mtime=$(stat -c %Y -- "$f" 2>/dev/null || true)
        [[ "$mtime" =~ ^[0-9]+$ ]] && [ $((now - mtime)) -ge 5 ] || continue
        { exec {pfd}<"$f"; } 2>/dev/null || continue
        prc=0; flock -n "$pfd" || prc=$?
        if [ "$prc" -eq 0 ]; then
            rm -f -- "$f" 2>/dev/null || true
        fi
        exec {pfd}>&-
    done
    return 0
}

# _gate_turn_ticket_make <who> <qdir> — create and flock a FIFO ticket in <qdir>.
# Locks a dot-prefixed temp file first, then atomically renames it to `<ts>-<pid>.ticket`, so no
# peer can ever observe an unlocked live ticket. Sets _GATE_TURN_TICKET and _GATE_TURN_TICKET_FD.
_gate_turn_ticket_make() {
    local who="$1" qdir="$2" mypid="${BASHPID:-$$}" tmp ts pid_pad ticket rc
    mkdir -p "$qdir" || return 2
    tmp="$qdir/.tmp.${mypid}.${RANDOM}"
    _GATE_TURN_TICKET="$tmp"
    exec {_GATE_TURN_TICKET_FD}>"$tmp" || { _GATE_TURN_TICKET=""; return 2; }
    rc=0; flock -n "$_GATE_TURN_TICKET_FD" || rc=$?
    if [ "$rc" -ne 0 ]; then
        _gate_turn_cleanup_ticket
        echo "$who: flock failed with exit $rc; nothing was run" >&2
        return 2
    fi
    ts=$(date +%s%N 2>/dev/null || true)
    case "$ts" in
        ''|*[!0-9]*) ts="$(date +%s)000000000" ;;
    esac
    while [ "${#ts}" -lt 20 ]; do ts="0$ts"; done
    printf -v pid_pad '%010d' "$mypid"
    ticket="$qdir/${ts}-${pid_pad}.ticket"
    if ! mv -f -- "$tmp" "$ticket" 2>/dev/null; then
        _gate_turn_cleanup_ticket
        echo "$who: cannot enqueue turn ticket in $qdir; nothing was run" >&2
        return 2
    fi
    _GATE_TURN_TICKET="$ticket"
    return 0
}

# gate_builds_load <who> — set GATE_BUILDS, the builds this machine runs at a time (0 = no bound), and
# GATE_BUILDS_EXTRA, how many more it allows while EXTRA_BUILD_MB of memory is free. The first that is set wins:
# CODESCOUT_GATE_BUILDS=N, then the older CODESCOUT_GATE_ONE_BUILD=1|0 (1 build, no bound), each from the environment and
# then from ${XDG_CONFIG_HOME:-~/.config}/codescout/gate-pool.env; else the RAM of the machine: 1 under
# SMALL_MACHINE_MB, 2 and one extra under LARGE_MACHINE_MB, no bound above. Returns 2 on a bad value.
gate_builds_load() {
    local who="$1" cfgdir="${XDG_CONFIG_HOME:-${HOME:+$HOME/.config}}" file="" from name val="" ram
    [ -z "$cfgdir" ] || file="$cfgdir/codescout/gate-pool.env"
    GATE_BUILDS=0; GATE_BUILDS_EXTRA=0
    for from in env file; do
        for name in CODESCOUT_GATE_BUILDS CODESCOUT_GATE_ONE_BUILD; do
            if [ "$from" = env ]; then val="${!name:-}"
            elif [ -r "$file" ]; then val=$(sed -n "s/^$name=//p" "$file" | tail -n 1); fi
            [ -z "$val" ] || break 2
        done
    done
    if [ -z "$val" ]; then
        ram="$(machine_ram_mb)"
        if machine_is_mid; then GATE_BUILDS=2; GATE_BUILDS_EXTRA=1
        elif [[ "$ram" =~ ^[0-9]+$ ]] && [ "$ram" -lt "$SMALL_MACHINE_MB" ]; then GATE_BUILDS=1; fi
        return 0
    fi
    if [ "$name" = CODESCOUT_GATE_ONE_BUILD ]; then
        case "$val" in 0|1) ;; *)
            echo "$who: CODESCOUT_GATE_ONE_BUILD must be 1 or 0, got '$val'; nothing was run" >&2
            return 2 ;;
        esac
    elif ! [[ "$val" =~ ^[0-9]{1,2}$ ]]; then
        echo "$who: CODESCOUT_GATE_BUILDS must be a whole number of builds (0 = no bound), got '$val'; nothing was run" >&2
        return 2
    fi
    GATE_BUILDS=$((10#$val))
}

# _gate_turn_file <pool> <n> — the lock file of permit <n>. Permit 0 keeps the name `turn.lock`, which scripts of
# before 2026-12-30 take in other worktrees.
_gate_turn_file() { if [ "$2" -eq 0 ]; then printf '%s/turn.lock' "$1"; else printf '%s/turn-%s.lock' "$1" "$2"; fi; }

# _gate_turn_holders <pool> — the lines that the holders of the plain permits wrote, joined by "; ".
_gate_turn_holders() {
    local n line out=""
    for ((n = 0; n < GATE_BUILDS; n++)); do
        line=""; { IFS= read -r line < "$(_gate_turn_file "$1" "$n")"; } 2>/dev/null
        [ -z "$line" ] || out+="${out:+; }$line"
    done
    printf '%s' "$out"
}

# _gate_turn_extra_held <pool> — true while a run holds an extra permit.
_gate_turn_extra_held() {
    local n file
    for ((n = GATE_BUILDS; n < GATE_BUILDS + GATE_BUILDS_EXTRA; n++)); do
        file="$(_gate_turn_file "$1" "$n")"
        [ ! -e "$file" ] || flock -n "$file" true || return 0
    done
    return 1
}

# _gate_turn_grab <who> <pool> — take a free permit: GATE_TURN_FD holds its lock and GATE_TURN_FILE names it. Returns 1,
# holding nothing, when all are held (or the extra one lacks its memory), 2 when flock fails.
_gate_turn_grab() {
    local who="$1" pool="$2" n rc avail
    for ((n = 0; n < GATE_BUILDS + GATE_BUILDS_EXTRA; n++)); do
        if [ "$n" -ge "$GATE_BUILDS" ]; then
            avail="$(ram_mem_available_mb)"
            [[ "$avail" =~ ^[0-9]+$ ]] && [ "$avail" -ge "$EXTRA_BUILD_MB" ] || return 1
        fi
        GATE_TURN_FILE="$(_gate_turn_file "$pool" "$n")"
        # Opened for append: a plain > would empty the holder's line.
        exec {GATE_TURN_FD}>>"$GATE_TURN_FILE" || { unset GATE_TURN_FD; return 2; }
        rc=0; flock -n "$GATE_TURN_FD" || rc=$?
        if [ "$rc" -eq 0 ]; then
            [ "$n" -lt "$GATE_BUILDS" ] && _gate_turn_extra_held "$pool" || return 0
            # The run with the extra permit still builds, so this one would be one more than GATE_BUILDS.
            avail="$(ram_mem_available_mb)"
            [[ "$avail" =~ ^[0-9]+$ ]] && [ "$avail" -ge "$EXTRA_BUILD_MB" ] && return 0
            rc=1
        fi
        exec {GATE_TURN_FD}>&-; unset GATE_TURN_FD
        [ "$rc" -eq 1 ] || { echo "$who: flock failed with exit $rc; nothing was run" >&2; return 2; }
    done
    return 1
}

# gate_turn_take <who> — A FEW BUILDS AT A TIME ON THIS MACHINE, first come, first served. Unless gate_builds_load finds
# no bound, every unnamed lease, rb.sh and
# mutation-probe.sh first take a permit: the lock `<pool>/turn.lock` or `<pool>/turn-<n>.lock`, held on GATE_TURN_FD
# until the run ends. It is not CODESCOUT_GATE_POOL_MAX=1: that bound drops slot 1, the incremental one, and never saw a release build, which has a
# target dir of its own. 2026-12-26, a laptop with 30 GB of RAM: one rustc of this crate takes up to 6 GB, two builds
# overlapped in 4.8 of the 21.7 hours that held a lease in two days, and swap was full.
# Contended waiters queue in FIFO order via locked ticket files in `<pool>/turn-queue/` (`<epoch_ns>-<pid>.ticket`).
# When uncontended and no live ticket is queued, the fast path takes a permit directly without creating a ticket
# (re-checking the queue once after acquiring it and yielding if a waiter finished enqueueing concurrently).
# Each ticket stays flocked and heartbeated (capped at <=10s per poll) while its waiter is alive: a SIGKILLed waiter's
# unlocked ticket is pruned without PID-reuse hazards, and a SIGSTOPped waiter whose heartbeat exceeds
# CODESCOUT_GATE_TURN_STALE_S (default 35s) is skipped without unlinking so it does not stall the machine and regains
# its FIFO position upon SIGCONT. Only the oldest live, non-stale ticket may take a permit, and waiting runs
# report holder changes and queue position.
# The wait is that of a full pool (CODESCOUT_GATE_POOL_WAIT_S, CODESCOUT_GATE_POOL_POLL_S), and twice as long for the
# first in line: a run reaches the front within one limit, so it always has at least one whole limit there before it
# gives up its place (2026-12-27: a gate at position 1 was refused at 1800s and started again at position 4). It is
# still bounded, because a holder can hang. The holder writes a line
# into the lock file, and a waiting run prints it. CODESCOUT_GATE_TURN, exported by the holder, lets a script that runs
# inside the turn pass (a gate.sh under mutation-probe.sh) instead of waiting for its own parent. A NAMED slot is the
# operator's and takes no turn. Returns 0 to go on, 2 with "nothing was run".
gate_turn_take() {
    local who="$1" pool="${CODESCOUT_GATE_POOL:-$HOME/.cache/codescout-gate}" qdir what
    local holder="" last_holder="" waited=0 rc mypid="${BASHPID:-$$}" step sleep_start wait_rc limit head_limit
    local _gt_old_exit _gt_old_int _gt_old_term _gt_old_hup
    gate_builds_load "$who" || return 2
    [ "$GATE_BUILDS" -gt 0 ] || return 0
    qdir="$pool/turn-queue"
    # One name for the pool, whichever permit is held: a child of this run asks "am I inside a turn of this pool?".
    [ "${CODESCOUT_GATE_TURN:-}" != "$pool/turn.lock" ] || return 0
    pool_wait_load "$who" || return 2
    mkdir -p "$pool" || return 2
    if [ "$GATE_BUILDS" -eq 1 ]; then what="one build at a time"; else what="$GATE_BUILDS builds at a time"; fi

    # Fast path: if no older live ticket is queued, try the permits directly without creating a ticket.
    _gate_turn_ahead "$who" "$qdir" "" || return 2
    if [ "$GATE_TURN_AHEAD" -eq 0 ]; then
        rc=0; _gate_turn_grab "$who" "$pool" || rc=$?
        [ "$rc" -ne 2 ] || return 2
        if [ "$rc" -eq 0 ]; then
            # Re-check the queue once while holding the permit so a waiter that finished
            # enqueueing during our fast-path attempt is not jumped.
            if ! _gate_turn_ahead "$who" "$qdir" ""; then
                exec {GATE_TURN_FD}>&-; unset GATE_TURN_FD
                return 2
            fi
            if [ "$GATE_TURN_AHEAD" -eq 0 ]; then
                printf '%s pid %s in %s since %s\n' "$who" "$mypid" "$PWD" "$(date '+%H:%M:%S')" > "$GATE_TURN_FILE"
                export CODESCOUT_GATE_TURN="$pool/turn.lock"
                return 0
            fi
            exec {GATE_TURN_FD}>&-; unset GATE_TURN_FD
        fi
    fi

    # Contended: if POOL_WAIT_S is 0, refuse immediately without enqueueing a ticket.
    if [ "$POOL_WAIT_S" -eq 0 ]; then
        holder=$(_gate_turn_holders "$pool")
        if [ "$GATE_TURN_AHEAD" -gt 0 ]; then
            echo "$who: $GATE_TURN_AHEAD older run(s) are already queued for this machine's turn (last holder: ${holder:-unknown}); nothing was run. Run again when they end (CODESCOUT_GATE_BUILDS)" >&2
        else
            echo "$who: another build still has this machine's turn after 0s (${holder:-unknown holder}); nothing was run. Run again when it ends (CODESCOUT_GATE_BUILDS)" >&2
        fi
        gate_pool_event turn_refused who="$who" waited_s=0 holder="$holder"
        return 2
    fi

    _gt_old_exit=$(trap -p EXIT)
    _gt_old_int=$(trap -p INT)
    _gt_old_term=$(trap -p TERM)
    _gt_old_hup=$(trap -p HUP)
    _gate_turn_install_traps "$_gt_old_exit" "$_gt_old_int" "$_gt_old_term" "$_gt_old_hup"

    if ! _gate_turn_ticket_make "$who" "$qdir"; then
        _gate_turn_cleanup_ticket
        _gate_turn_restore_traps "$_gt_old_exit" "$_gt_old_int" "$_gt_old_term" "$_gt_old_hup"
        return 2
    fi

    # Cap per-iteration sleep at 10s so queued waiters heartbeat well under the 35s staleness cutoff
    # and a head waiter with a large CODESCOUT_GATE_POOL_POLL_S never leaves the machine idle for minutes.
    step="$POOL_POLL_S"
    [ "$step" -le 10 ] || step=10
    head_limit=$((POOL_WAIT_S * 2))

    while :; do
        # Refresh ticket mtime on every poll so peers can tell a live waiter from a SIGSTOPped one.
        touch -- "$_GATE_TURN_TICKET" 2>/dev/null || true
        # Read holder BEFORE scanning the queue; because a winner unlinks its ticket BEFORE writing
        # its holder line, any peer seeing the new holder is guaranteed not to double-count its ticket.
        holder=$(_gate_turn_holders "$pool")
        if ! _gate_turn_ahead "$who" "$qdir" "$_GATE_TURN_TICKET"; then
            _gate_turn_cleanup_ticket
            _gate_turn_restore_traps "$_gt_old_exit" "$_gt_old_int" "$_gt_old_term" "$_gt_old_hup"
            return 2
        fi
        if [ "$GATE_TURN_AHEAD" -eq 0 ]; then
            rc=0; _gate_turn_grab "$who" "$pool" || rc=$?
            if [ "$rc" -eq 0 ]; then
                # Unlink our ticket BEFORE writing the new holder line (while holding the permit).
                _gate_turn_cleanup_ticket
                printf '%s pid %s in %s since %s\n' "$who" "$mypid" "$PWD" "$(date '+%H:%M:%S')" > "$GATE_TURN_FILE"
                _gate_turn_restore_traps "$_gt_old_exit" "$_gt_old_int" "$_gt_old_term" "$_gt_old_hup"
                export CODESCOUT_GATE_TURN="$pool/turn.lock"
                [ "$waited" -eq 0 ] || gate_pool_event turn_waited who="$who" waited_s="$waited" holder="$holder"
                return 0
            fi
            if [ "$rc" -ne 1 ]; then
                _gate_turn_cleanup_ticket
                _gate_turn_restore_traps "$_gt_old_exit" "$_gt_old_int" "$_gt_old_term" "$_gt_old_hup"
                return 2
            fi
            # Safe to refresh holder when GATE_TURN_AHEAD == 0 (we are already queue position 1).
            holder=$(_gate_turn_holders "$pool")
        fi

        limit="$POOL_WAIT_S"
        [ "$GATE_TURN_AHEAD" -gt 0 ] || limit="$head_limit"
        if [ "$waited" -ge "$limit" ]; then
            if [ "$GATE_TURN_AHEAD" -gt 0 ]; then
                echo "$who: $GATE_TURN_AHEAD older run(s) still ahead in queue after ${waited}s (last holder: ${holder:-unknown}); nothing was run, and this run lost its place. Run again when they end, or raise CODESCOUT_GATE_POOL_WAIT_S (now $POOL_WAIT_S) to wait longer (CODESCOUT_GATE_BUILDS)" >&2
            else
                echo "$who: another build still has this machine's turn after ${waited}s (${holder:-unknown holder}); nothing was run, and this run lost its place. Run again when it ends, or raise CODESCOUT_GATE_POOL_WAIT_S (now $POOL_WAIT_S) to wait longer (CODESCOUT_GATE_BUILDS)" >&2
            fi
            gate_pool_event turn_refused who="$who" waited_s="$waited" holder="$holder"
            _gate_turn_cleanup_ticket
            _gate_turn_restore_traps "$_gt_old_exit" "$_gt_old_int" "$_gt_old_term" "$_gt_old_hup"
            return 2
        fi
        if [ "$waited" -eq 0 ]; then
            if [ "$GATE_TURN_AHEAD" -gt 0 ]; then
                echo "$who: $what on this machine (CODESCOUT_GATE_BUILDS): waiting up to ${POOL_WAIT_S}s, or ${head_limit}s once first in line (queue position $((GATE_TURN_AHEAD + 1)), $GATE_TURN_AHEAD older run(s) queued; last holder: ${holder:-unknown}), no slot held" >&2
            else
                echo "$who: $what on this machine (CODESCOUT_GATE_BUILDS): waiting up to ${head_limit}s for ${holder:-another build}, no slot held" >&2
            fi
            last_holder="$holder"
        elif [ -n "$holder" ] && [ "$holder" != "$last_holder" ]; then
            if [ "$GATE_TURN_AHEAD" -gt 0 ]; then
                echo "$who: still waiting (${waited}s/${limit}s, queue position $((GATE_TURN_AHEAD + 1)), $GATE_TURN_AHEAD older run(s) queued): last holder is now $holder" >&2
            else
                echo "$who: still waiting (${waited}s/${limit}s, queue position 1): turn is now held by $holder" >&2
            fi
            last_holder="$holder"
        fi
        # Sleep in the background with the ticket's lock fd closed so signals interrupt wait immediately
        # and the sleep process never holds it.
        sleep_start=$SECONDS
        sleep "$step" {_GATE_TURN_TICKET_FD}>&- &
        _GATE_TURN_SLEEP_PID=$!
        wait_rc=0; wait "$_GATE_TURN_SLEEP_PID" 2>/dev/null || wait_rc=$?
        if [ "$wait_rc" -ge 128 ]; then
            # Interrupted by a returning caller signal trap: stop the leftover sleep child
            # and account only for actual elapsed seconds before re-polling.
            kill "$_GATE_TURN_SLEEP_PID" 2>/dev/null || true
            wait "$_GATE_TURN_SLEEP_PID" 2>/dev/null || true
            _GATE_TURN_SLEEP_PID=""
            waited=$((waited + SECONDS - sleep_start))
        else
            _GATE_TURN_SLEEP_PID=""
            waited=$((waited + step))
        fi
    done
}

# lease_gate_target <who> [slot] — lease a cargo target dir and export CARGO_TARGET_DIR. Sets
# GATE_POOL and GATE_TIER (ram|disk). <slot> is:
#   (none)   the lowest free RAM slot when the opt-in RAM tier is configured and admitted,
#            else the lowest free slot of the disk pool gate.sh and with-slot.sh share. A tier
#            that is configured but refused says why on stderr and the disk lease goes ahead; an
#            unconfigured one says nothing, and RAM_SLOTS=0 is configured with no slots to lease.
#   N        exactly disk slot-N.
#   ram-N    exactly RAM slot-N. Returns 2, running nothing, when the tier is not configured or
#            not admitted, N is outside 0 … RAM_SLOTS-1, or the slot is held or absent: a named
#            slot never falls back to the other tier.
# With SLOT_RAM_ONLY=1 (with-slot.sh --ram) an unnamed lease takes a RAM slot or none: it returns 3, holding nothing and
# exporting nothing, where it would go to the disk pool.
# A disk lease is tended; an UNNAMED RAM lease empties its own slot over RAM_CEILING_MB (ram_slot_ceiling); both tiers evict build scripts and workspace crates compiled for
# another checkout. An UNNAMED RAM lease is then admitted against the pool budget (ram_pool_fits), idle
# RAM slots being emptied oldest lease first to make room; when it still does not fit, it releases the
# RAM slot and goes to disk, saying why. A named ram-N slot is never budgeted, never empties a
# neighbour and is never refused for budget. An UNNAMED disk lease is admitted against the pool budget
# (disk_budget_admit): free slots are emptied to make room, and when the pool still does not fit the
# lease returns 2, running nothing. A named disk slot N is never budgeted. Whether the RAM tier is configured is read off the RETURN CODES of
# ram_tier_load_config and ram_tier_admit, never off the RAM_* globals: after a refusal they
# keep stale values.
# slot_reset_on_settings_change <who> <tree> — the lease's last step before the build. Cargo hashes the debug
# level and the incremental switch into every unit, so a tree built under other settings keeps its old outputs
# next to the new ones (measured 2026-12-15 on a small crate: 71 MB where a cold build held 55 MB; pool log: a disk
# slot went from 34 GB to 50 GB when it moved to the settings of lease_gate_target). The record is
# `<tree>/.codescout-build-env`, one line with the two values this lease exports. When it differs, or is missing
# from a tree that holds anything but dot files (a slot built before the record), the tree is emptied: every entry
# except the `.codescout-*` stamps, which belong to the pool. A fresh or empty tree is only stamped, and says nothing.
# The caller does not call it for a NAMED slot, which is the operator's to inspect or repair.
slot_reset_on_settings_change() {
    local who="$1" tree="$2" want have="" file="$2/.codescout-build-env"
    want="debug=${CARGO_PROFILE_DEV_DEBUG-<unset>} incremental=${CARGO_INCREMENTAL-<unset>}"
    [ -r "$file" ] && IFS= read -r have < "$file"
    if [ "$have" != "$want" ] && [ -n "$(find "$tree" -mindepth 1 -maxdepth 1 ! -name '.codescout-*' -print -quit 2>/dev/null)" ]; then
        echo "$who: $tree was built with other build settings (${have:-no record}, now $want); emptying it, so this run builds cold and the old outputs do not stay beside the new" >&2
        find "$tree" -mindepth 1 -maxdepth 1 ! -name '.codescout-*' -exec rm -rf -- {} + 2>/dev/null
    fi
    mkdir -p "$tree" 2>/dev/null && printf '%s\n' "$want" > "$file"
}

# ram_lease_unnamed <who> — one try for an UNNAMED lease of the RAM tier. Returns 0 holding the lease (GATE_TIER=ram);
# 1 holding nothing, with RAM_SKIP, and with RAM_BUSY=1 when a later try can succeed (every slot held, or a budget is
# short after every idle slot was emptied). The budget is tested AFTER the ceiling and the lessee evictions, which
# shrink the own slot and so change its need.
ram_lease_unnamed() {
    local who="$1" disk_pool="$GATE_POOL" rc=0
    RAM_SKIP=""; RAM_BUSY=0
    ram_tier_check_mount "$who" || return 1
    lease_ram_target "$who" "" "$(ram_slot_order)" || return 1
    ram_slot_ceiling "$who"
    lease_evict_lessee "$who"
    ram_pool_fits "$who" || rc=$?
    if [ "$rc" -eq 1 ]; then
        RAM_BUSY=1
        ram_pool_make_room "$who" && return 0
    fi
    [ "$rc" -ne 0 ] || return 0
    exec {SLOT_FD}>&-
    unset SLOT SLOT_DIR SLOT_FD
    GATE_POOL="$disk_pool"; GATE_TIER=disk
    return 1
}

# ram_lease_wait <who> — ram_lease_unnamed, tried again every POOL_POLL_S seconds for at most RAM_WAIT_S while the tier is
# busy, holding nothing between tries. The RAM tier keeps the writes of a build off the SSD (2.3 GB for a small
# `--lib` rebuild), so a short wait is better than the disk pool. Returns 1, with RAM_SKIP, for the disk pool.
ram_lease_wait() {
    local who="$1" waited=0
    until ram_lease_unnamed "$who"; do
        [ "$RAM_BUSY" -eq 1 ] && [ "$waited" -lt "$RAM_WAIT_S" ] || return 1
        [ "$waited" -gt 0 ] ||
            echo "${RAM_SKIP/RAM tier skipped/RAM tier busy}; waiting up to ${RAM_WAIT_S}s for it, then going on without it (CODESCOUT_GATE_RAM_WAIT_S), no slot held" >&2
        sleep "$POOL_POLL_S"; waited=$((waited + POOL_POLL_S))
    done
    [ "$waited" -gt 0 ] || return 0
    echo "$who: a RAM slot is free after ${waited}s; going on" >&2
    gate_pool_event ram_waited who="$who" waited_s="$waited"
}

lease_gate_target() {
    local who="$1" slot="${2:-}" n disk_pool rc cargo_env=0 max waited refused first_refused
    local incr="$SLOT_INCR_N" first="" trees=2 by_checkout="${SLOT_PREFER_INCR:-0}"
    case "${CODESCOUT_GATE_INCR_SLOT:-on}" in on) ;; off) incr="" ;; *)
        echo "$who: CODESCOUT_GATE_INCR_SLOT must be on or off, got '$CODESCOUT_GATE_INCR_SLOT'; nothing was run" >&2
        return 2 ;;
    esac
    # A mid-size machine with the disk to spare keeps a tree per checkout: slots 1 and up are all incremental, and every
    # with-slot.sh run goes to the tree of its checkout. How many builds run at a time is gate_turn_take's to say.
    if machine_is_mid; then
        trees="$MID_POOL_TREES"
        [ -z "$incr" ] || incr="$(seq -s ' ' 1 $((trees - 1)))"
        [ "${SLOT_BY_CHECKOUT:-0}" != 1 ] || by_checkout=1 # the disk pool only: the RAM tier has few incremental slots
    fi
    GATE_POOL="${CODESCOUT_GATE_POOL:-$HOME/.cache/codescout-gate}"
    disk_pool="$GATE_POOL"
    GATE_TIER=disk
    RAM_SKIP=""
    # The turn comes first: memory is measured when this run may start, not while another build still fills it.
    [ -n "$slot" ] || gate_turn_take "$who" || return 2
    mem_floor_wait "$who" || return 2
    case "$slot" in
        ram-*)
            n="${slot#ram-}"
            case "$n" in
                ''|*[!0-9]*) echo "$who: --slot wants ram-<whole number>, got '$slot'; nothing was run" >&2; return 2 ;;
            esac
            if ! ram_tier_load_config "$who"; then
                [ -z "$RAM_SKIP" ] || echo "$RAM_SKIP" >&2
                echo "$who: --slot $slot names the RAM tier, which is not configured or not usable here, and a named slot never falls back to the disk pool; nothing was run (CODESCOUT_GATE_RAM_POOL)" >&2
                return 2
            fi
            if ! ram_tier_admit "$who"; then
                echo "$RAM_SKIP" >&2
                echo "$who: --slot $slot names the RAM tier, which is not admitted now, and a named slot never falls back to the disk pool; nothing was run" >&2
                return 2
            fi
            # More than 9 digits is out of range whatever RAM_SLOTS is, and keeps the arithmetic safe.
            if [ "${#n}" -gt 9 ] || [ "$((10#$n))" -ge "$RAM_SLOTS" ]; then
                echo "$who: --slot $slot is outside the RAM tier's slots (CODESCOUT_GATE_RAM_SLOTS=$RAM_SLOTS, numbered from 0); nothing was run" >&2
                return 2
            fi
            lease_ram_target "$who" "$((10#$n))" || {
                echo "$who: --slot $slot was not leased from the RAM tier ($RAM_POOL); nothing was run" >&2
                return 2
            }
            ;;
        '')
            # RAM_SLOTS=0 is a valid config with no slots to lease: straight to disk, saying nothing.
            if ram_tier_load_config "$who" && [ "$RAM_SLOTS" -gt 0 ]; then
                pool_wait_load "$who" || return 2
                ram_lease_wait "$who" || true
            fi
            [ -z "$RAM_SKIP" ] || { echo "$RAM_SKIP" >&2; gate_pool_event ram_skip who="$who" reason="$RAM_SKIP"; }
            ;;
    esac
    # A NAMED slot (--slot ram-N) is the operator's explicit choice, often to repair or inspect that
    # very tree: it is never budgeted, never empties a neighbour and is never refused for budget.
    [ "$GATE_TIER" != ram ] || [ -z "$slot" ] || lease_evict_lessee "$who"
    [ "$GATE_TIER" = ram ] || [ "${SLOT_RAM_ONLY:-0}" != 1 ] || return 3
    if [ "$GATE_TIER" != ram ]; then
        # The pool holds at most CODESCOUT_GATE_POOL_MAX unnamed leases at once (default 2, or MID_POOL_TREES; 0 = no bound). The
        # budget below bounds the SUM of the slots, and nothing else bounded their number: on 2026-12-20 two held
        # slots and a third run owed 3 x COLD on a laptop disk, and the run was refused. A named slot is never bounded.
        max="${CODESCOUT_GATE_POOL_MAX:-$trees}"
        case "$max" in ''|*[!0-9]*|[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]*)
            echo "$who: CODESCOUT_GATE_POOL_MAX must be a whole number of slots (0 turns the bound off), got '$max'; nothing was run" >&2
            return 2 ;;
        esac
        max=$((10#$max)); [ "$max" -gt 0 ] && [ -z "$slot" ] || max=""
        # An unnamed lease that finds the pool full, or over the disk budget while a peer holds a slot, WAITS for that
        # peer (pool_wait_load), holding nothing between polls. A named slot never waits, and a budget that no peer can
        # cure (no other slot is held) refuses at once. The refusal is said once, when the wait ends.
        pool_wait_load "$who" || return 2
        waited=0
        while :; do
            refused=""
            # Read here, after the wait for the turn: runs that wait together would else all name the same oldest tree.
            # shellcheck disable=SC2086 # $incr is a list of numbers
            [ "$by_checkout" != 1 ] || first="$(slots_by_checkout "$disk_pool" $incr)"
            rc=0; slot_lease "$GATE_POOL" slot- "$who" "$slot" "$max" "$first" || rc=$?
            if [ "$rc" -eq 1 ]; then
                refused="all $max disk slots are held (CODESCOUT_GATE_POOL_MAX)"
                POOL_REFUSAL_MSG="$who: all $max disk slots are held by other runs (CODESCOUT_GATE_POOL_MAX); nothing was run. Run again when one ends, or raise the setting"
                POOL_REFUSAL_EVT=(pool_full who="$who" max="$max")
            else
                [ "$rc" -eq 0 ] || return 2
                # KEEP follows the bound: a free slot numbered over it is a burst's leftover.
                slot_tend "$who" "$GATE_POOL" slot- CODESCOUT_GATE_POOL_KEEP "$trees" "$SLOT_DIR" slot_remove_dir || return 2
                lease_evict_lessee "$who"
                # A NAMED slot is the operator's choice and is never budgeted, as a named ram-N slot is not.
                if [ -z "$slot" ]; then
                    rc=0; disk_budget_admit "$who" "$GATE_POOL" || rc=$?
                    if [ "$rc" -ne 0 ]; then
                        exec {SLOT_FD}>&-
                        unset SLOT SLOT_DIR SLOT_FD
                        [ "$rc" -eq 1 ] || return 2
                        refused="the disk pool is over its budget and $DISK_PEERS other slot(s) are held"
                        POOL_REFUSAL_MSG="$DISK_REFUSAL_MSG"
                        POOL_REFUSAL_EVT=(disk_refused "${DISK_REFUSAL_EVT[@]}")
                        [ "$DISK_PEERS" -gt 0 ] || waited="$POOL_WAIT_S"
                    fi
                fi
            fi
            [ -n "$refused" ] || break
            if [ "$waited" -ge "$POOL_WAIT_S" ]; then
                echo "$POOL_REFUSAL_MSG" >&2
                gate_pool_event "${POOL_REFUSAL_EVT[@]}"
                return 2
            fi
            if [ "$waited" -eq 0 ]; then
                echo "$who: $refused; waiting up to ${POOL_WAIT_S}s for a slot (CODESCOUT_GATE_POOL_WAIT_S), no slot held" >&2
                first_refused="$refused"
            fi
            sleep "$POOL_POLL_S"; waited=$((waited + POOL_POLL_S))
        done
        if [ "$waited" -gt 0 ]; then
            echo "$who: a slot is free after ${waited}s; going on" >&2
            gate_pool_event pool_waited who="$who" waited_s="$waited" reason="$first_refused"
        fi
    fi
    # Build settings that halve a slot and drop `incremental`, the main source of slot growth (pool log, 2026-12-14
    # to 15: a disk slot held 29 to 31 GB without them, a RAM slot 11 to 13 GB with them, for the same code). They
    # come AFTER the pool block, so a RAM lease given up above never carries them into the disk run, and the tier a
    # lease ENDS in picks its knob: CODESCOUT_GATE_RAM_CARGO_ENV for RAM, CODESCOUT_GATE_DISK_CARGO_ENV for disk
    # (0 turns it off; anything else leaves it on). lease_ram_target stays free of exports. A variable the caller
    # already set, even to an empty value, is left alone; each is decided on its own.
    if [ "$GATE_TIER" = ram ]; then
        [ "$RAM_CARGO_ENV" -ne 1 ] || cargo_env=1
    elif [ "${CODESCOUT_GATE_DISK_CARGO_ENV:-1}" != 0 ]; then
        cargo_env=1
    fi
    if [ "$cargo_env" -eq 1 ]; then
        [ -n "${CARGO_PROFILE_DEV_DEBUG+x}" ] || export CARGO_PROFILE_DEV_DEBUG=line-tables-only
        # Unset, not 1, in the incremental slot: sccache refuses an explicit CARGO_INCREMENTAL.
        if [ "$GATE_TIER" = ram ]; then ram_slot_is_incr "$SLOT" || incr=""
        else case " $incr " in *" $SLOT "*) ;; *) incr="" ;; esac; fi
        [ -n "${CARGO_INCREMENTAL+x}" ] || [ -n "$incr" ] || export CARGO_INCREMENTAL=0
    fi
    gate_rustflags_apply "$who"
    # A NAMED slot is the operator's, to repair or inspect: it is never emptied for a change of settings.
    [ -n "$slot" ] || slot_reset_on_settings_change "$who" "$SLOT_DIR"
    export CARGO_TARGET_DIR="$SLOT_DIR"
    rustc_wrapper_apply
    gate_pool_watch "$who"
}

# rustc_threads_default <who> — set CODESCOUT_RUSTC_THREADS, the threads of rustc's parallel frontend for the crate
# `codescout` (scripts/slot-bin/rustc-wrapper; 0 = off), unless the caller set it. with-slot.sh calls it; gate.sh and
# rb.sh do not, so the release evidence comes from the compiler as it ships. 2026-12-30, 24 threads, peers building:
# the `--lib` test binary took 95 and 99 s with 8 threads against 161 and 181 s, and an incremental rebuild 45 and 46 s
# against 57 and 60 s. It takes about 3 GB more memory, so a small machine keeps it off. So does a large one: there
# gate.sh shares its slots with with-slot.sh and would rebuild the workspace units after each of its runs.
rustc_threads_default() {
    if [ -z "${CODESCOUT_RUSTC_THREADS:-}" ]; then
        if machine_is_mid; then CODESCOUT_RUSTC_THREADS=8; else CODESCOUT_RUSTC_THREADS=0; fi
        export CODESCOUT_RUSTC_THREADS
    fi
    [[ "$CODESCOUT_RUSTC_THREADS" =~ ^[0-9]{1,2}$ ]] || {
        echo "$1: CODESCOUT_RUSTC_THREADS must be a whole number of threads (0 = off), got '$CODESCOUT_RUSTC_THREADS'; nothing was run" >&2
        return 2
    }
}

# rustc_wrapper_apply — put scripts/slot-bin/rustc-wrapper in place of the bare `sccache` that the checkout's
# .cargo/config.toml names. A checkout that names none, and a RUSTC_WRAPPER of the caller, are left alone.
rustc_wrapper_apply() {
    [ -z "${RUSTC_WRAPPER+x}" ] || return 0
    grep -q '^rustc-wrapper = "sccache"' "$(checkout_of .)/.cargo/config.toml" 2>/dev/null || return 0
    [ -x "$RUSTC_WRAPPER_SH" ] || return 0
    export RUSTC_WRAPPER="$RUSTC_WRAPPER_SH"
}

# ram_gib <bytes> — print <bytes> in GiB with one decimal and a G, or ? when it is not a whole number (an
# unreadable mm_stat or df field). The tier's figures are report only: they never decide anything.
ram_gib() {
    if [[ "$1" =~ ^[0-9]{1,15}$ ]]; then awk -v n="$1" 'BEGIN { printf "%.1fG", n / 1073741824 }'
    else printf '?'
    fi
}

# ram_tier_figures — print the zram figures of the leased RAM tier, for gate.sh: mm_stat fields 1
# (orig_data_size, the logical bytes), 3 (mem_used_total, the RAM bytes) and 4 (mem_limit, the cap), and
# the free space of $GATE_POOL from `df -Pm`. A figure that cannot be read prints as ?; it never fails.
ram_tier_figures() {
    local free
    free="$(df -Pm -- "$GATE_POOL" 2>/dev/null | awk 'NR == 2 { print $4; exit }')"
    if [[ "$free" =~ ^[0-9]{1,15}$ ]]; then free=$((free * 1048576)); else free=""; fi
    printf '%s logical, %s RAM of %s cap, %s free' \
        "$(ram_gib "$(ram_mmstat_field 1)")" "$(ram_gib "$(ram_mmstat_field 3)")" \
        "$(ram_gib "$(ram_mmstat_field 4)")" "$(ram_gib "$free")"
}

# ram_tier_report — print `gate.sh: tier RAM (<dev>): <figures>`. Call it only after a RAM lease
# (GATE_TIER=ram, with RAM_DEV, RAM_MMSTAT and GATE_POOL set by it). Always returns 0.
ram_tier_report() {
    printf 'gate.sh: tier RAM (%s): %s\n' "$RAM_DEV" "$(ram_tier_figures)"
}

# slot_drop_incremental <who> <tree> [why] — call it where the lessee of <tree> has just changed, before the
# new stamp is written, or with a <why> for another cause (slot_tend, over the ceiling). It removes the `incremental` directory of every
# profile (slot_profiles, as in the eviction above). It leaves the compiled units: a registry crate is meant to be shared.
#
# WHY. The incremental state of rustc belongs to the absolute path of the source. A new checkout does
# not use it: the first build of a new lessee took 140.7 s with the state of another path, against
# 31.0 s at an unchanged path (2026-11-23, experiments E4 and E5). E12 ran two plain slots at the
# same time on the same commits, one with the old `incremental` and one without: 554 s against 549 s,
# and 458 s against 456 s with the roles swapped. What it keeps is 9.3 GB to 22.3 GB of a slot that
# nobody uses. A slot of the constant-path mode (scripts/in-canon-ns.sh) is the exception, because
# its next lessee builds at the same path and does use the state: it carries the marker
# `.codescout-canon-path`, and nothing is removed there. CODESCOUT_SLOT_GC=off keeps everything.
slot_drop_incremental() {
    local who="$1" tree="$2" d n=0
    local why="${3:-its lessee changed, and a new checkout does not use it}"
    [ "${CODESCOUT_SLOT_GC:-on}" != off ] || return 0
    [ ! -e "$tree/.codescout-canon-path" ] || return 0
    while IFS= read -r d; do
        d="$d/incremental"
        [ -d "$d" ] || continue
        rm -rf -- "$d"; n=$((n + 1))
    done < <(slot_profiles "$tree")
    [ "$n" -eq 0 ] || echo "$who: removed the incremental state of $tree (directories: $n): $why (CODESCOUT_SLOT_GC=off keeps it)" >&2
}

# slot_drop_pins <who> <tree> — call it holding a lease. tests/cli_doc.rs links the `codescout` binary
# of its run to `.cli_doc-pin-<pid>` in the binary's directory, so that a peer's build cannot replace
# the file under the test, and removes only the links older than 6 hours. A lease makes the slot
# single-run, so no pin that exists at lease time belongs to a run that is still going: a day of gates
# left 192 of them, 11 distinct binaries, 4.30 GB (10.6% of a slot, 2026-11-23, E7).
# CODESCOUT_SLOT_GC=off keeps them.
slot_drop_pins() {
    local who="$1" tree="$2" p n=0
    [ "${CODESCOUT_SLOT_GC:-on}" != off ] || return 0
    while IFS= read -r -d '' p; do
        rm -f -- "$p"; n=$((n + 1))
    done < <(find "$tree" -maxdepth 3 -type f -name '.cli_doc-pin-*' -print0 2>/dev/null)
    [ "$n" -eq 0 ] || echo "$who: removed test pin links of $tree (links: $n): no other run holds this slot (CODESCOUT_SLOT_GC=off keeps them)" >&2
}

# slot_drop_failed_rustc <who> <tree> — call it holding a lease. Cargo keeps the output of `rustc -vV` in
# `<tree>/.rustc_info.json`, a failed one too, and replays it without starting rustc. One refused sccache
# connection then fails every later run in the slot at once, while sccache answers again (2026-12-27, two
# runs lost after 28 and 14 minutes in the queue). Cargo writes the file again.
slot_drop_failed_rustc() {
    local who="$1" info="$2/.rustc_info.json"
    grep -q '"success":false' "$info" 2>/dev/null || return 0
    rm -f -- "$info"
    echo "$who: removed $info: it held a failed rustc call, which cargo would replay in every run" >&2
}

# rustc_threads_mark <tree> — say in the tree that a run with the parallel frontend builds in it.
rustc_threads_mark() {
    [ "${CODESCOUT_RUSTC_THREADS:-0}" = 0 ] || { mkdir -p "$1" 2>/dev/null && : > "$1/.codescout-rustc-threads"; }
}

# rustc_units_settle <who> <tree> — cargo does not see the parallel frontend (the wrapper adds it), so a unit built with it
# looks fresh to a run without it. A run with it marks the tree; one without it (gate.sh, rb.sh) drops the workspace
# units of a marked tree. Every path that builds in a slot or in a preset CARGO_TARGET_DIR calls it.
rustc_units_settle() {
    local stamp="$2/.codescout-lessee" owner="" here
    if [ "${CODESCOUT_RUSTC_THREADS:-0}" != 0 ]; then rustc_threads_mark "$2"; return 0; fi
    [ -e "$2/.codescout-rustc-threads" ] || return 0
    here="$(checkout_of .)"; [ -n "$here" ] || return 0
    { IFS= read -r owner < "$stamp"; } 2>/dev/null
    echo "$1: $2 holds units of the parallel rustc frontend; this run builds the workspace crates without it" >&2
    rm -f -- "$stamp"
    slot_evict_foreign_members "$1" "$2" "$here" "${CARGO_HOME:-$HOME/.cargo}"
    # The tree keeps its lessee: a nested run sees another path (scripts/in-canon-ns.sh), and a preset tree has none.
    if [ -n "$owner" ]; then printf '%s\n' "$owner" > "$stamp"; else rm -f -- "$stamp"; fi
    rm -f -- "$2/.codescout-rustc-threads"
}

# checkout_of <dir> — print the git toplevel that <dir> lies in, or nothing outside git. An exported GIT_DIR or
# GIT_WORK_TREE (a git hook, a script) would name one tree for every directory, and cargo does not read them.
checkout_of() { env -u GIT_DIR -u GIT_WORK_TREE git -C "$1" rev-parse --show-toplevel 2>/dev/null; }

# lease_evict_lessee <who> — call it holding a lease. The lessee is whichever checkout the command
# will build, which is the cwd's, not the one this script lives in. Outside a git tree there is
# none, and nothing is evicted.
lease_evict_lessee() {
    rustc_units_settle "$1" "$SLOT_DIR"
    slot_evict_foreign_build_scripts "$1" "$SLOT_DIR" "$(checkout_of .)" "${CARGO_HOME:-$HOME/.cargo}"
    slot_evict_foreign_members "$1" "$SLOT_DIR" "$(checkout_of .)" "${CARGO_HOME:-$HOME/.cargo}"
    slot_drop_pins "$1" "$SLOT_DIR"
    slot_drop_failed_rustc "$1" "$SLOT_DIR"
}

# cargo_manifest_arg <args...> — print the value of `--manifest-path`, in either form and before any `--`; returns 1
# when there is none.
cargo_manifest_arg() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --) return 1 ;;
            --manifest-path) [ $# -ge 2 ] || return 1; printf '%s' "$2"; return 0 ;;
            --manifest-path=*) printf '%s' "${1#--manifest-path=}"; return 0 ;;
        esac
        shift
    done
    return 1
}

# proc_started <pid> — print the start time of a running process; nothing for one that is gone or a zombie. With the
# pid it names one process, and `exec` keeps both. Without /proc it prints nothing.
proc_started() {
    local line
    { IFS= read -r line < "/proc/$1/stat"; } 2>/dev/null || return 0
    set -- ${line##*) } # the fields after the command name: the state is the first, the start time the 20th
    [ "$1" = Z ] || printf '%s' "${20}"
}

# cargo_builds <cargo args...> — false when the subcommand is one that writes no compiled unit, or there is none
# (`cargo --version`). An unknown subcommand counts as a build.
cargo_builds() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --color|--config|-C|-Z) shift ;; # cargo's global options with a separate value
            +*|-*) ;;
            fmt|metadata|locate-project|tree|fetch|update|generate-lockfile|version|help) return 1 ;;
            *) return 0 ;;
        esac
        [ $# -eq 0 ] || shift
    done
    return 1
}

# slot_cargo_enter <who> <cargo args...> — call it in a leased slot (SLOT_DIR), from the process (or a subshell of the
# process) that then `exec`s cargo with these arguments, or a command that runs it. When cargo builds another checkout
# than the slot's owner on record, the slot changes hands as at a lease (lease_evict_lessee). The checkout is the git
# toplevel of the manifest's directory, so a subdirectory is the same one, and nothing is evicted there.
#
# TWO CHECKOUTS AT THE SAME TIME cannot share a slot: cargo holds no lock while the tests run, so the second build
# would replace the binary under the first run. While a cargo of another checkout still runs, this returns 2 and says
# so. It does not wait, because that run may be a server the caller stops only after the second one. Each run is
# recorded as `<pool>/cargo-runs-<N>/<pid>`: its start time, its checkout and its PID namespace. It is not a held
# lock, which a daemon that the run leaves behind would keep. It is beside the slot, not in it, because `cargo clean`
# removes the slot's directory, and the owner stamp with it: a run on record names the owner before the stamp does.
slot_cargo_enter() {
    local who="$1" dir=. runs="${SLOT_DIR%/*}/cargo-runs-${SLOT_DIR##*-}" here owner="" manifest fd run live="" start of ns in
    shift
    cargo_builds "$@" || return 0
    if manifest=$(cargo_manifest_arg "$@"); then dir=$(dirname -- "$manifest"); fi
    [ -d "$dir" ] || dir=. # cargo itself reports the bad path
    here=$(checkout_of "$dir")
    mkdir -p "$runs" && { exec {fd}> "$runs/lock"; } && flock "$fd" || {
        echo "$who: cannot record this cargo run in $runs; it was not started" >&2
        return 2
    }
    [ -r "$SLOT_DIR/.codescout-lessee" ] && IFS= read -r owner < "$SLOT_DIR/.codescout-lessee"
    ns=$(readlink /proc/self/ns/pid 2>/dev/null)
    for run in "$runs"/[0-9]*; do
        [ -e "$run" ] || continue
        start=""; of=""; in=""
        { IFS= read -r start; IFS= read -r of; IFS= read -r in; } < "$run"
        [ "$in" = "$ns" ] || continue # its pid names nothing here
        if [ -n "$start" ] && [ "$(proc_started "${run##*/}")" = "$start" ]; then live="${run##*/}"; owner="$of"
        else rm -f -- "$run"; fi
    done
    if [ "$owner" != "$here" ]; then
        if [ -n "$live" ]; then
            echo "$who: cargo (pid $live) still runs in this slot for ${owner:-a tree outside git}, so cargo for ${here:-a tree outside git} was not started: it would replace the binaries under that run. Run one after the other, or lease one slot per checkout" >&2
            exec {fd}>&-
            return 2
        fi
        ( CDPATH='' cd -- "$dir" && lease_evict_lessee "$who" )
    elif [ -n "$live" ] && [ -n "$here" ] && [ ! -e "$SLOT_DIR/.codescout-lessee" ]; then
        # A clean during that run took the stamp. The units are this checkout's, so nothing is evicted.
        mkdir -p "$SLOT_DIR" && printf '%s\n' "$here" > "$SLOT_DIR/.codescout-lessee"
    fi
    rustc_threads_mark "$SLOT_DIR" # a `cargo clean`, or a gate.sh of this lease, may have taken the mark
    printf '%s\n%s\n%s\n' "$(proc_started "$$")" "$here" "$ns" > "$runs/$$" || {
        echo "$who: cannot record this cargo run in $runs; it was not started" >&2
        return 2
    }
    exec {fd}>&-
}

# test_tmp_base — print the TMPDIR that this machine's git-ignored .cargo/config.local.toml gives cargo
# (`[env] TMPDIR = "/abs/path"`; .cargo/config.toml includes the file when it exists), or nothing. A machine
# whose /tmp and /dev/shm are RAM names a disk folder there, so test temp files stay off RAM. The search
# walks up from the checkout's top, as cargo does, so a linked worktree under .worktrees/ finds the main
# checkout's file. The file is parsed, never sourced; a value that is not an absolute path is ignored.
test_tmp_base() {
    local dir file
    dir=$(git rev-parse --show-toplevel 2>/dev/null) || dir=$PWD
    while :; do
        file="$dir/.cargo/config.local.toml"
        if [ -f "$file" ]; then
            sed -n 's|^[[:space:]]*TMPDIR[[:space:]]*=[[:space:]]*"\(/[^"]*\)"[[:space:]]*$|\1|p' "$file" | head -n 1
            return 0
        fi
        [ "$dir" = / ] && return 0
        dir=$(dirname -- "$dir")
    done
}

# use_test_tmp_base <who> — when test_tmp_base names a folder and TMPDIR is unset, create the folder (mode
# 700) and export TMPDIR to it, as cargo's [env] does without `force`: a TMPDIR the caller set wins. Sets
# TEST_TMP_BASE to the folder or to "". Always returns 0.
use_test_tmp_base() {
    TEST_TMP_BASE=$(test_tmp_base)
    [ -n "$TEST_TMP_BASE" ] && [ -z "${TMPDIR:-}" ] || return 0
    if mkdir -p -m 700 -- "$TEST_TMP_BASE" 2>/dev/null; then
        export TMPDIR="$TEST_TMP_BASE"
    else
        echo "$1: cannot create $TEST_TMP_BASE (TMPDIR in .cargo/config.local.toml); TMPDIR stays unset" >&2
        TEST_TMP_BASE=""
    fi
    return 0
}

# Print the nearest .git or .jj ancestor, checking the physical path first and
# then the input spelling. Some tests walk parents without resolving symlinks.
# Return 1 when no marker exists, 2 when the directory cannot be resolved.
tmp_marker_above() {
    local logical="$1" physical dir
    physical=$(CDPATH= cd -P -- "$logical" 2>/dev/null && pwd -P) || return 2
    [[ "$logical" = /* ]] || logical="$PWD/$logical"
    local -a starts=("$physical")
    [ "$logical" = "$physical" ] || starts+=("$logical")
    for dir in "${starts[@]}"; do
        while :; do
            if [ -e "$dir/.git" ] || [ -e "$dir/.jj" ]; then
                printf '%s\n' "$dir"
                return 0
            fi
            [ "$dir" = / ] && break
            dir=$(dirname -- "$dir")
        done
    done
    return 1
}

# sccache_server_fix <command word> — keep the sccache server's TMPDIR alive for the run that follows.
# `.cargo/config.toml` sets `rustc-wrapper = "sccache"`. A client that finds no server starts one that keeps
# the TMPDIR of that client for good. gate.sh gives its nextest commands a private TMPDIR and removes the
# directory when it exits, so a server started by such a command made every later compile of every session
# fail with `sccache: error: Failed to create temp dir ... No such file or directory`, and the message names
# no fix (2026-12-19: three gates lost, about 25 minutes). Two steps, both in the caller's own environment:
#   1. no server on the port: start one here, so its TMPDIR is the caller's and not a later command's;
#   2. a server whose TMPDIR no longer exists: stop it and start it again. It fails every compile as it is,
#      so the restart takes nothing from another session that works now. One line on stderr says so.
# It does nothing unless the command word is `cargo`, `sccache` and `ss` are on PATH, RUSTC_WRAPPER (which
# replaces the config value) is unset or names sccache or our wrapper of it, and CODESCOUT_SCCACHE_PREFLIGHT is not `off`. The
# port is SCCACHE_SERVER_PORT or 4226. A server of another user, or one whose environment cannot be read, is
# left alone. Always returns 0: it is a courtesy, never a reason to fail a run.
# The server it starts appends its starts and stops to SCCACHE_ERROR_LOG (default ~/.cache/sccache-server.log):
# a server stopped while a client waits fails that client with `Failed to read response header`, and a server
# with no log leaves no record of when it went. SCCACHE_LOG and SCCACHE_ERROR_LOG set by the caller win.
# sccache does not start when it cannot open its log, so a log that cannot be written is left out.
# The idle limit is the SCCACHE_IDLE_TIMEOUT line of .cargo/config.toml, which says why; one the caller set wins.
sccache_server_start() {
    local log="${SCCACHE_ERROR_LOG-${HOME:-}/.cache/sccache-server.log}" idle="${SCCACHE_IDLE_TIMEOUT:-}"
    [ -n "$idle" ] || idle=$(sed -n 's/^SCCACHE_IDLE_TIMEOUT *= *"\([0-9]*\)".*/\1/p' \
        "$(dirname "${BASH_SOURCE[0]}")/../.cargo/config.toml" 2>/dev/null) || :
    # Close leased lock fds before starting the daemon so sccache can never inherit and hold
    # slot-N.lock or turn.lock past the end of this run.
    (
        [ -z "${SLOT_FD:-}" ] || exec {SLOT_FD}>&-
        [ -z "${GATE_TURN_FD:-}" ] || exec {GATE_TURN_FD}>&-
        if { : >> "$log"; } 2>/dev/null; then
            SCCACHE_IDLE_TIMEOUT="${idle:-600}" SCCACHE_ERROR_LOG="$log" SCCACHE_LOG="${SCCACHE_LOG-sccache::server=info}" \
                sccache --start-server
        else
            unset SCCACHE_ERROR_LOG
            SCCACHE_IDLE_TIMEOUT="${idle:-600}" sccache --start-server
        fi
    ) >/dev/null 2>&1
}

sccache_server_fix() {
    [ "${CODESCOUT_SCCACHE_PREFLIGHT:-on}" = off ] && return 0
    [ "$(basename -- "${1:-}")" = cargo ] || return 0
    command -v sccache >/dev/null 2>&1 && command -v ss >/dev/null 2>&1 || return 0
    case "${RUSTC_WRAPPER-sccache}" in *sccache|"$RUSTC_WRAPPER_SH") ;; *) return 0 ;; esac
    local port="${SCCACHE_SERVER_PORT:-4226}" pid tmp
    pid=$(ss -H -ltnp "sport = :$port" 2>/dev/null | sed -n 's/.*users:(("sccache",pid=\([0-9]*\),.*/\1/p' | head -n 1)
    if [ -z "$pid" ]; then
        sccache_server_start
        return 0
    fi
    tmp=$(tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | sed -n 's/^TMPDIR=//p' | head -n 1)
    if [ -n "$tmp" ] && [ ! -d "$tmp" ]; then
        sccache --stop-server >/dev/null 2>&1
        sccache_server_start
        echo "sccache: restarted the server on port $port (pid $pid): its TMPDIR $tmp no longer exists, so every compile through it failed with 'Failed to create temp dir'." >&2
    fi
    return 0
}
