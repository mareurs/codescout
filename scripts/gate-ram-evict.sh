#!/usr/bin/env bash
# Empty the idle RAM slots of the gate's opt-in RAM tier. Takes no arguments; meant for a
# machine-local timer (a systemd user timer every 30 seconds is the expected shape; the timer
# is not in the repo). Design: docs/superpowers/specs/2026-10-31-gate-ram-tier-design.md, section 6.
#
# WHY IT EXISTS. A lease already empties idle RAM slots to make room (ram_pool_make_room), but
# only when a gate runs. RAM that nobody leases stays pinned by the zram device for as long as
# the machine is up, so something has to run when no gate does.
#
# A slot is emptied when `flock -n` takes its lock (the ONLY proof it is idle, see the header of
# scripts/slot-pool.sh) AND one of:
#   - its last lease is at least CODESCOUT_GATE_RAM_IDLE_MIN minutes old. The last-lease time is
#     the mtime of <slot>/.codescout-lessee, which every lease rewrites. Lock-file mtimes are NOT
#     usable: every scan reopens the lock files.
#   - it has no stamp (a slot nobody has leased since the stamp was lost counts as the oldest);
#   - memory is short. Then the slot leased longest ago goes first, one at a time:
#       - MemAvailable is under CODESCOUT_GATE_RAM_MEM_FLOOR_MB: until it is not, or no idle slot is left;
#       - the swap in use on disk grew by CODESCOUT_GATE_RAM_SWAP_MB or more since the last run, if that run was
#         at most 5 minutes ago: one slot per run (scripts/slot-pool.sh, ram_disk_swap_mb).
# The removal happens while the lock is held. The slot DIRECTORY goes; the lock file stays (lock
# files are never unlinked, and never created here). Only slot-0 ... slot-(RAM_SLOTS-1) are touched,
# and only a real directory: a symlink is never followed.
#
# stdout: one line per emptied slot, naming it and the reason. Nothing else is printed there.
# Exit 0: the tier is not configured, nothing is due, or slots were emptied.
# Exit 2: the config is invalid, the pool is not a zram mount with a RAM cap, `flock` is not found,
#         or an argument was given (stderr says which). Exit 1: a slot could not be emptied (stderr
#         says which). A `flock -n` that fails with a status other than 1 (1 is "held") is said on
#         stderr and skips that slot; it does not change the exit status.

set -u

if [ $# -ne 0 ]; then
    echo "usage: gate-ram-evict.sh   (takes no arguments; configure it as scripts/slot-pool.sh does)" >&2
    exit 2
fi

. "$(dirname "${BASH_SOURCE[0]}")/slot-pool.sh" || exit 2

who="gate-ram-evict.sh"

# The return code says whether a config exists; RAM_SKIP only says whether it is wrong.
if ! ram_tier_load_config "$who"; then
    [ -n "${RAM_SKIP:-}" ] || exit 0
    echo "$RAM_SKIP" >&2
    exit 2
fi
[ "$RAM_SLOTS" -gt 0 ] || exit 0
# Nothing is removed from a path that is not a capped zram mount.
if ! ram_tier_check_mount "$who"; then
    echo "$RAM_SKIP" >&2
    exit 2
fi
command -v flock >/dev/null 2>&1 || { echo "$who: flock not found; no slot can be proven idle" >&2; exit 2; }

now=$(date +%s)

# empty_slot <n> <reason> — call it holding the slot's lock.
empty_slot() {
    local dir="$RAM_POOL/slot-$1" size
    size=$(du -sm "$dir" 2>/dev/null | cut -f1)
    if slot_remove_dir "$dir"; then
        echo "$who: emptied $dir ($2)"
        gate_pool_event evicted who="$who" slot="$1" size_mb="${size:-}" reason="$2"
    else
        echo "$who: could not empty $dir ($2)" >&2
        rc=1
        return 1
    fi
}
# age_min <file> — whole minutes since <file> was written; nothing when it does not exist.
age_min() { local m; m=$(stat -c %Y -- "$1" 2>/dev/null) && echo $(((now - m) / 60)); }

swap=$(ram_disk_swap_mb)
last_file="$RAM_POOL/.disk-swap-mb"
grown=0
if [ "$RAM_SWAP_MB" -gt 0 ] && [[ "$swap" =~ ^[0-9]+$ ]] && [ -d "$RAM_POOL" ]; then
    last_age=$(age_min "$last_file"); last=""
    [ -z "$last_age" ] || IFS= read -r last < "$last_file"
    if [[ "$last" =~ ^[0-9]+$ ]] && [ "$last_age" -le 5 ] && [ $((swap - last)) -ge "$RAM_SWAP_MB" ]; then grown=$((swap - last)); fi
    printf '%s\n' "$swap" > "$last_file"
fi
if [ "$grown" -gt 0 ]; then : > "$RAM_POOL/.disk-swap-growing"; else rm -f -- "$RAM_POOL/.disk-swap-growing"; fi

# One `evict_scan` line per 10 minutes, and one per run under pressure: a line every 30 seconds would fill the pool log.
scan_file="$RAM_POOL/.evict-scan-logged"
scan_age=$(age_min "$scan_file")
log_scan=0
[ -n "$scan_age" ] && [ "$scan_age" -lt 10 ] || log_scan=1

rc=0
emptied=0
scan=""
for ((n = 0; n < RAM_SLOTS; n++)); do
    dir="$RAM_POOL/slot-$n"
    lock="$dir.lock"
    [ -e "$lock" ] || continue              # never create a lock file; no lock, no proof of idleness
    exec {fd}>"$lock" || continue
    if flock -n "$fd"; then flock_rc=0; else flock_rc=$?; fi
    # 1 is "held", the normal case. Any other status means flock itself failed, which proves nothing
    # about the slot: say so, or a broken flock reads as a machine with nothing to empty.
    if [ "$flock_rc" -gt 1 ]; then
        echo "$who: flock failed with exit $flock_rc on $lock; slot-$n was not examined" >&2
    fi
    # For the pool log (bug 1a6ad4aa9d098477): each slot's size, held or idle, minutes since its lease.
    if [ "$log_scan" -eq 1 ]; then
        sz=$(du -sm "$dir" 2>/dev/null | cut -f1); age_n=$(age_min "$dir/.codescout-lessee")
        scan="$scan${scan:+,}$n:${sz:-0}:$([ "$flock_rc" -eq 1 ] && echo held || echo idle):${age_n:-none}"
    fi
    if [ "$flock_rc" -eq 0 ]; then
        # Everything below is decided under the lock, so a lease cannot change the slot meanwhile.
        if [ -d "$dir" ] && [ ! -L "$dir" ]; then
            age=$(age_min "$dir/.codescout-lessee")
            if [ -z "$age" ]; then empty_slot "$n" "no stamp" && emptied=1
            elif [ "$age" -ge "$RAM_IDLE_MIN" ]; then empty_slot "$n" "idle for $age min" && emptied=1
            fi
        fi
    fi
    exec {fd}>&-
done
[ "$emptied" -eq 0 ] || ram_settle

# Memory is read after the idle slots went: what they gave back may be enough.
avail=$(ram_mem_available_mb)
pressure=0
if [[ "$avail" =~ ^[0-9]+$ ]]; then
    [ "$avail" -ge "$RAM_MEM_FLOOR_MB" ] || pressure=1
else
    echo "$who: cannot read MemAvailable from ${CODESCOUT_GATE_RAM_MEMINFO:-/proc/meminfo}; the memory-pressure rule is skipped" >&2
fi
if [ "$pressure" -eq 1 ] || [ "$grown" -gt 0 ]; then
    while read -r _ n; do
        dir="$RAM_POOL/slot-$n"
        [ -d "$dir" ] && [ ! -L "$dir" ] || continue
        exec {fd}>"$dir.lock" || continue
        if flock -n "$fd"; then
            if [ "$pressure" -eq 1 ]; then why="MemAvailable ${avail}M is below the ${RAM_MEM_FLOOR_MB}M floor"
            else why="the swap in use on disk grew by ${grown}M since the last run"; fi
            if empty_slot "$n" "memory pressure: $why"; then
                grown=0
                ram_settle
                avail=$(ram_mem_available_mb)
                [[ "$avail" =~ ^[0-9]+$ ]] && [ "$avail" -lt "$RAM_MEM_FLOOR_MB" ] || { exec {fd}>&-; break; }
                pressure=1
            fi
        fi
        exec {fd}>&-
    done < <(ram_slots_by_age)
fi
if [ "$log_scan" -eq 1 ] || [ "$pressure" -eq 1 ]; then
    gate_pool_event evict_scan who="$who" slots="$scan" mem_available_mb="${avail:-}" pressure="$pressure" idle_min="$RAM_IDLE_MIN" disk_swap_mb="${swap:-}"
    [ ! -d "$RAM_POOL" ] || : > "$scan_file"
fi
exit "$rc"
