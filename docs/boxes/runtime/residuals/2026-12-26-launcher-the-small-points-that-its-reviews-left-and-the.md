---
kind: entry
status: open
title: 'Launcher: the small points that its reviews left, and the decisions taken while it was built'
created: 2026-12-26
entry_kind: residual
log:
- '2026-12-26 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
status_since: 2026-12-26
---

The launcher was built in seven tasks, each reviewed. The final review ruled that these small points may stay. The line numbers are those of the review, so search by name. The recovery after a death has its own entry: 2026-12-26-launcher-what-the-last-review-of-the-recovery-after-a-server.

**Small points that stay**
- (task 1) release.rs:65-70 the refusal prints the PATH entry, not the file it resolves to, and a failed canonicalize reads as a mismatch
- (task 1) index_state.rs:209 build_id_of hashes an executable too; make its body marker::sha256_of
- (task 2) router.rs:351 a client request with the id of an open swapReady can lose its answer; the pump asks only for client claude-code, which uses number ids
- (task 2) router.rs:407 an answer nested deeper than 128 levels is not booked; one sentence in the doc of relay
- (task 3) pump.rs:831 a program that cannot be read at that moment marks the release as not installed for the whole session; store it only when a hash was read, else ask again at the next look
- (task 3) no test for close_on_exec in Pump::new, nor for the can_serve/until filter before take_back
- (task 3) O_NONBLOCK stays set on client_out after the launcher ended; matters only for a shared stdout
- (task 3) tests/launcher.rs:955 needs the swap within 1.5 s; :871 has margins of 500 and 300 ms; with_stderr (:1186) passes when the test name in its string is stale
- (task 4) pump.rs:627 a signal while the only child is a restarted one: exit code 1 even if that child ended with 0
- (task 4) a client that runs another build than the codescout on its PATH gets no launcher and nothing says so (one line on stderr or in status?)
- (task 5) after take_back nothing corrects the swap line the agent already read; the comment "no id of this buffer is below it" is too strong when the clock steps back
- (task 5) a codescout installed as a wrapper script shows release_waiting for ever (server hashes the binary, marker the script)
- (task 5) records with ids of the old counter (@bg_00000012) can be listed as this handle's job for a session that reconnected onto this release; ends when they age out
- (task 5) a @bg_ handle that this server evicted while its job runs says "Re-run the original command" (older than this change)
- (task 5) two comments say only jobs of a gone server are listed (output_buffer.rs:796, :2505)
- (task 6) src/cli/release.rs:207 relies on SIGUSR1 having a lower number than SIGTERM (Linux only); release take has no end-to-end test through run(); the same-user check has no test

**Decisions taken during the build, with the cost if wrong**
- A: Router also has `take_back(&mut self) -> Vec<Out>` (list_changed to Client) for the return to the old child after `current_died` — change_over does not fit there — cost if wrong: one method.
- B: a restarted child is greeted as Next, then change_over; while no child is current the pump holds the client's lines — one path for each start — cost: a delay of a call during the restart.
- C: code that reads the marker takes the path as an argument inside; only the outermost call uses default_path().
- D: tests that swap the real binary call pump::run with a Config, not main().
- E: a child that dies before it answered the client's own initialize ends the launcher with that child's code (1 for a signal), as today; no restart.
- G: ids of server requests are rewritten per child after the first (codescout-<n>-<id>), and current_died cancels open questions at the client — an answer must never approve another question — cost: those few lines are re-serialized, not byte for byte.
- H: the quiet time holds for the second swapReady too — spec section 3 describes one moment with both conditions — cost: a waiting child lives a little longer.
- I: the program hash before start and when proven replaces /proc/<pid>/exe (spec 4.1) — the brief says so; spec text to be corrected in Task 7 — cost: none seen.
- J: a child told to end is killed after 25 s in every case — a hung server must not stay for the life of the session — cost: a very slow clean end is cut.
- L: a stop passes the same signal on and leaves the child's stdin open for 2 s; replaces "as SIGTERM" of the plan — the exit record must keep naming the signal — cost: a stop in one sandbox takes 2 s more.
- M: the launcher's options go right after `start` — every argument form of start must work with a marker — cost: none.
- N: an undelivered compile notice is a sixth blocker — the notice would be lost for ever — cost: a swap waits for the next tool call plus the quiet time.
- O: the ids hold the low 32 bits of the clock in ms, so "from before the swap" is said only of an id made before the swap time (wrapping comparison); a later one keeps the present text — a false reason sends the agent the wrong way — cost: one comparison.
- P: when the dead server's job behind a @bg_ handle still runs, the hint does not say "run the command again" — a second run beside the first is harm — cost: none.
- Q: a subagent can take the once-only line (concern 2) — accepted: the old-handle hint says the same at the moment it matters.
- R: status gives the live blockers, not the last reason for no (spec) — newer and simpler; correct the spec in Task 7.
- T: finished jobs of a gone server are listed with exit code and log, and no "run the command again" there — a repeated deploy is harm, and after a swap this is the usual case — cost: a wider record lookup.
- U: for @file_ the lead is "; read the file again" — the brief's text names a wrong step — cost: none.
- W: a newer child that started over 90 s ago beside a living older one is waiting, and the older one is the served one — the old one is stopped 60 s after the change, so it would be gone — cost if wrong: a wrong label in two reports.
- BB: the server that takes over after a death refuses calls in its default project until an activate, when the dead one had another project active (known from its slot) — the reviewer's launcher-side refusal of the next call leaves parallel calls and subagents open — cost if wrong: more code in the recovery path, one needless activate after a rare crash.
- DD: the three Minors and three test gaps of the re-review stay out of this branch and are filed — the skill allows one fix wave, none is worse than before the launcher, each needs a crash — cost if wrong: after a rare crash an agent that activates by bare id can write in a member of the same name, with the path in the answer.
