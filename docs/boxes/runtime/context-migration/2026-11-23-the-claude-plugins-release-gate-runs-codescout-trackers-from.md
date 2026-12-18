---
kind: entry
status: blocked
title: The claude-plugins release gate runs `codescout trackers` from the dev build of `experiments`, which the manual calls unreleased
created: 2026-11-23
entry_kind: friction
log:
- '2026-11-23 open created codescout:aac04bfc-277b-441d-9a77-fb82cd05d632'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether the claude-plugins release gate pins a minimum codescout build
status_since: 2026-12-17
---

**What happened:** `migrating-trackers.test.sh` takes the first `codescout` on `PATH`. In a normal shell that is `~/.cargo/bin/codescout`, a symlink to `/home/marius/work/claude/codescout/target/release/codescout`. Inside a codescout `run_command` the first one is the self-bin copy (`~/.cache/codescout/self-bin/<hash>/codescout`). Both print `codescout 0.15.0`. `docs/manual/src/concepts/tracker-migration.md` says the command is "Unreleased — on the `experiments` branch only. Not in v0.15.0".

**Effect:** the claude-plugins `release.sh` pre-flight (`./tests/run-all.sh`) is red or green by whatever the codescout working tree built last. It went red on 2026-11-23 for a deliberate codescout change ([[2026-11-23-a-plugin-test-that-pins-how-many-files-trackers-apply]]).

**Not decided:** a minimum build to require; a skip when the binary predates the command (the test already skips when `trackers --help` fails); a fixture binary only for releases. Each costs something, and none is chosen.

## Now

Waits on the operator: whether to pin a minimum `codescout` build for the claude-plugins release gate. The skip when the binary lacks `trackers` and the binary name in the output exist (claude-plugins `7c2752b9`); `migrating-trackers.test.sh` still takes the first `codescout` on PATH. Checked 2026-12-17.
