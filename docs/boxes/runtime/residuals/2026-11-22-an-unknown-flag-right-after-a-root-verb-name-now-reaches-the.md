---
kind: entry
status: done
title: An unknown flag right after a root-verb name now reaches the script instead of failing in clap
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: merge review of the box timeline, 2026-11-22
status_since: 2026-11-23
---

**Open.** The timeline work added `allow_hyphen_values` on the Python `verb` argument (the clap definition of the `verb` argument of the box command), so `codescout box top --foo` passes `--foo` to the script where it was a clap error; known flags such as `--json` and `--help` are still parsed after a key (checked in clap_builder 4.6.0, by reading). Decide whether a root-verb script should see an unknown flag, and pin the choice with a test.

## Closed

Decided 2026-11-23: a root-verb script sees the unknown flag, as the default stays. The box API is lenient by decision (adr 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it): a verb that cannot tell what a flag means passes it on and the script says what it does not take, which costs the agent no extra call, and a refusal in clap would. The scripts parse their own flags, and `codescout box <key> <verb> --help` prints the usage of the script.

Pinned by `a_root_verb_sees_a_flag_that_box_does_not_know` (tests/cli_box.rs): a root script prints `sys.argv[1:]` and gets `--foo x`. Commit 28a2390cf, patch-id 6ce51d35b255a697c1d6decc02d7aec5d5c985d5 (git patch-id --stable). An earlier version of this note said the existing tests covered it; none did, and the test above is new.
