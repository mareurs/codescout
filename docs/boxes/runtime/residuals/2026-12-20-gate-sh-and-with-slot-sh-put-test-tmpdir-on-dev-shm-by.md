---
kind: entry
status: done
title: gate.sh and with-slot.sh put test TMPDIR on /dev/shm by design; the machine rule of 2026-12-21 says never /tmp or /dev/shm
closed: 2026-12-20
created: 2026-12-20
entry_kind: residual
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-20 open -> done codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
status_since: 2026-12-20
---

**What is left:** a decision. On 2026-12-21 a peer session (h1-env-boxes, at the operator's request) reported that /tmp (16 GB tmpfs) and /dev/shm are RAM shared by every session, and that the OOM killer and earlyoom killed processes, among them a merge gate (exit 143). The rule it sent: temp files on disk (e.g. TMPDIR=$HOME/.cache/<repo>-tmp), never /tmp or /dev/shm; one heavy suite at a time.

**Where the repository disagrees:** `scripts/gate.sh` (GATE_TMP, default base `CODESCOUT_GATE_TMPFS_BASE=/dev/shm`) gives the nextest commands a TMPDIR on tmpfs, chosen on purpose: faster in 3 of 3 pairs, at most 38 MB used (knowledge/reference `gate-tmpdir-on-tmpfs-vs-btrfs-for-the-nextest-test-phase`), and /dev/shm because a stray `.git` appeared in /tmp and ~/.cache/cc-tmp (bug 3c5fa35d9d2754a7). `scripts/with-slot.sh` `relocate_tmp` moves TMPDIR to `/dev/shm/codescout-targeted-tmp-<uid>` when a `.git` is above it. `src/tools/native_provenance_fence.rs` writes `/tmp/codescout-native-provenance-test-*` whatever TMPDIR is (1875 of them on 2026-12-21).

**Measured 2026-12-21 00:45:** /tmp 5.8 GB used of 16 GB; codescout-named entries in /tmp are under 4 MB together. So the gate's tmpfs files are small; the RAM pressure is more likely parallel builds and test processes than codescout temp files. Not verified per process.

**Done-condition:** the conflict between the measured gate design and the machine rule goes to an Opus subagent (CLAUDE.md "Decision Conflicts"), which proposes keep / amend / supersede; the user chooses; then the env defaults (`CODESCOUT_GATE_TMPFS_BASE`, `CODESCOUT_WITH_SLOT_TMP_BASE`) change or stay.

## Closed

Decided in knowledge/adr 2026-12-20-test-temp-files-go-to-the-tmpdir-a-git-ignored-cargo-config and merged as 555aa30d6; this machine's .cargo/config.local.toml names ~/.cache/codescout-test-tmp.
