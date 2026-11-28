---
id: e64f73913b100c9f
kind: bug
status: fixed
title: peer idle-timeout test is the third load-sensitive step in a class fixed twice per-instance
tags:
- cluster/repro-env-diverges-from-gate-env
closed: 2026-09-09
last_observed: 2026-09-11
opened: 2026-09-01
owner: marius
related:
- '64efc41ac6686afb'
severity: low
unverified: 'STANDING — Pre-existence is NOT established — no bisect against 0ed6cb18 was run, and it remains INFEASIBLE: the rate is too low to separate signal from noise. The no-call-path argument makes causation by the T-7 diff implausible. Obs. 5-6 (peer, 2026-09-01) add two more full-`--workspace` failures on a ~6-session box but supply NO condition — the reporter''s "concurrent cargo holding the target lock" claim was retracted the same day by their own second run, which had zero lock waits and failed anyway. This session''s four runs refute total load (the HEAVIEST run passed, a lighter one failed). Sole surviving candidate is async-executor churn, and it does not survive its own first check either (equal other-failure counts produced opposite outcomes). Obs. 11 (2026-09-08) is the first WITHIN-RUN pair — lean passed and default failed minutes apart on one tree, same 16 `peer::` tests by name — and it EXONERATES the feature set as a code difference (default features, `peer::` only: 5/5 green). It does NOT identify the factor: 5 small runs have no power against this base rate, and reading them as one would repeat this file''s own retracted mistake. Its contribution is that both prior load claims likely measured a proxy, which is why their signs disagreed. No discriminating factor is known.'
---

## Summary
`peer::server::tests::run_exits_after_idle_timeout_with_no_connections` failed once in a full
parallel `cargo test --workspace` during the [[codex-pilot-checks-2026-10-13:T-7]] SDD run. This is the **third** step of the
class first filed as `docs/issues/archive/2026-07-03-parallel-test-suite-peer-and-mux-lock-flakiness.md`
(archived `fixed`), and the second recurrence — that file already records one, headed
*"the HOLDER step flakes too; fix covered only the reclaim step."*

The pattern is the finding. Each fix raised the real-time budget of **the step that had
flaked**, and the class then produced a different step. `2026-07-03` raised connect budgets
(`connect_with_retry` 50×20ms → 250×20ms, two inline loops, plus `peer/client.rs`);
`2026-07-05` added the mux holder step. Today's test measures neither — it asserts the server
**exits** after an idle period, so no connect budget covers it.

## Symptom (Effect)
One failure in one `cargo test --workspace` run. Not reproduced since.

## Reproduction
Not reliably reproducible. Measured 2026-09-01 on the fix commit `37f45079`:

| probe | result |
|---|---|
| the test in isolation, ×5 | 5/5 pass (1.13–1.42s each) |
| full `cargo test --workspace`, ×2 | 2/2 clean, exit 0, every result line `ok` |
| full workspace `--test-threads=1` (implementer) | 5030/5030 |
| full `cargo test --workspace` (implementer, parallel) | 4809 pass, this one fails |

So: real, load-sensitive, and low-rate.

## Environment
codescout worktree `audit-shards-t7` @ `37f45079`, forked from `experiments` `0ed6cb18`.
Linux, `nproc`-wide default parallelism, concurrent with a release build.

## Root cause
Not established, and deliberately not asserted. The 2026-07-03 file's own root cause reads
*"Unknown — not investigated beyond isolation"*, and nothing since has improved on that.

The working hypothesis that fits all three steps: **a test asserting a real-time property
under `nproc`-wide parallelism is asserting about the scheduler, not about the code.** Connect
readiness, flock reclaim and idle-timeout expiry are three different observations of the same
underlying quantity — whether this process got CPU inside a fixed wall-clock window.

## Evidence

### Reproduced twice, 2026-09-08 — published because it CONFIRMS, which is when a datapoint is
usually dropped

Two consecutive `cargo test --workspace` runs on `a762dceb` (an `agent::write_guard` change):
both `exit=101`, both **5245 passed / 1 failed**, both this test and nothing else. Immediately
after, **3/3 in isolation** in 1.15s each.

Recording a confirmation rather than only surprises, per § *Testing Discipline*'s recording-filter
law: a class whose ledger holds only the runs that surprised someone looks rarer than it is, and
the denominator is the thing no one writes down. **This is a denominator entry, not a catch.**

The load was nameable and self-inflicted, which is worth stating because it is the variable the
test is sensitive to: 11 live codescout sessions on this checkout at the time, and this session
had a second `--workspace` run in flight. `src/peer/` holds **zero** references to `write_guard`,
`WriteGuard` or `holder_record`, so there is no path from the diff under test to the failure.

One procedural note for whoever picks this up. The near-miss recorded in
`docs/issues/2026-09-08-a-claimed-bug-file-names-the-author-of-the-wip-that-reds-the-build.md` is
this test's failure mode aimed at people rather than at code: a session sees a red it did not
cause and reaches for its own diff. **Pre-announcing the red to the tree worked** — told in
advance that this one was load, two sessions correctly declined to investigate their own changes.
That is cheap and is currently the only thing standing in for the fix.
### Why this is a class instance, not a new bug
The prior fix's own text names the shape: *"the original fix had covered only the reclaim
step; the holder step flaked under a full parallel run."* That is fix-per-observed-instance
against a class with several members — CLAUDE.md § Testing Discipline's *"Mutate once per
guarded SITE, not once per feature"*, in its remediation form. Three sites, three separate
discoveries, no pass that enumerated them.

### Why it is not attributable to the T-7 change
Stated as an argument, not a proof. `host.rs` is a new module whose every item is
`#[expect(dead_code)]` because **nothing outside its own tests calls it** — Tasks 2 and 3 wire
it in. There is no call path from it to `peer::server`. What the change does do is add ~5 tests
to the binary, marginally increasing parallel load, which could aggravate a load-sensitive
timer without causing it.

**What was NOT done:** a bisect against `0ed6cb18`. At an unmeasured rate that did not
reproduce in two full runs, establishing pre-existence would need many runs. So "pre-existing"
is the hypothesis the mechanism supports and is *not* something this file asserts.


### Fourth observation — independent session, 2026-09-01, with load DIRECTLY observed

Added by `codescout-17` (not this file's author) because it bears on the `unverified:` field's
exact gap: *"2/2 clean full runs at a low flake rate cannot distinguish pre-existing from
aggravated."*

- **Where:** main checkout, `HEAD 72484f8d5817e4675191d84caaaad869abf78f71`, working tree
  carrying an unrelated `src/util/librarian_guard.rs` change and a peer's uncommitted
  `doctor.rs` edits. **No [[codex-pilot-checks-2026-10-13:T-7]] audit-shard code in the tree** — that work is in
  `.worktrees/audit-shards-t7`. Same failure, same message.
- **Result:** `cargo test --workspace` → 4804 passed / **1 failed**, the failure being this
  test: `run() did not exit within 10s of a 1s idle timeout`. Re-run in isolation
  (`cargo test --workspace run_exits_after_idle_timeout_with_no_connections`) → **ok in
  1.19s**.
- **The load was observed, not inferred.** Both cargo invocations printed
  `Blocking waiting for file lock on build directory`, and `ListAgents` reported two other
  interactive sessions **both `busy`** at the time. So this run has direct evidence for the
  scheduler hypothesis in *Root cause* rather than an appeal to plausibility — the process
  demonstrably was not getting the CPU it wanted.

**What this does and does not settle.** It does **not** establish pre-existence: no bisect was
run here either, so the `unverified:` field stands as written. What it adds is that the failure
reproduces in a tree **without** the [[codex-pilot-checks-2026-10-13:T-7]] diff, which strengthens the no-call-path argument from
implausible-by-reading to not-observed-to-need-it. Attribution to load is now backed by a
measured contention signal in at least one instance.

**Method note for whoever bisects.** This instance was nearly re-derived from scratch: the
isolation re-run had already been launched before a peer pointed out this file existed. The
file was **unreadable by `read_markdown`** — it is a tool-created bug file and therefore
stamped, so the librarian guard refused it, which is
`docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md` firing on
the corpus's newest file. Reaching it needed `artifact(action="find")` then
`artifact(action="get")`. Worth knowing if a future session looks for this record by path and
concludes it is absent.

Two further reproductions, reported by `fix-subagent-guide-injection-brief` (`.claude-kat`) on
2026-09-01, who deliberately did not edit this file. Recorded here because they are the first
observations to arrive with a **named condition** rather than a rate:

| probe | result | condition |
|---|---|---|
| full `cargo test --workspace` | fails | 6 live sessions **and** a concurrent cargo holding the target lock |
| full `cargo test --workspace` | fails | same |
| the test in isolation | passes, 1.13s against a 10s budget | quiet |

Their own reading: this "moved the rate from ~1-in-N to 2-of-2". They also confirm
`src/peer/server.rs` last changed 2026-08-18, so neither the [[codex-pilot-checks-2026-10-13:T-7]] diff nor their own
`src/prompts/` + `src/tools/guide.rs` change is in the call path — an independent restatement
of § *Why it is not attributable to the [[codex-pilot-checks-2026-10-13:T-7]] change*, from a session with a different diff.

**Why these two matter more than the rate they add.** Every prior observation reported a
frequency; these report a *condition*. A 2-of-2 rate under a condition someone can recreate is
the first thing here that makes the bisect in `unverified:` actually runnable — at ~1-in-N a
bisect against `0ed6cb18` cannot separate signal from noise, which is precisely why nobody has
run it. If the condition holds, the method changes from "re-run until it flakes" to "hold the
target lock and run once per candidate commit".

**And this session's own four runs cut partly AGAINST a simple load reading, which is why the
condition is still a candidate.** Measured 2026-09-01 during the `30b6fc41` work:

| run | scope | other failures | this test |
|---|---|---|---|
| mutation A (default returns `None`) | `--workspace --lib` | 11 | **failed** |
| mutation B (one tool opts out) | `--workspace --lib` | 1 | passed |
| gate, lean lane | `--workspace --no-default-features` | 0 | passed |
| gate, default lane | `--workspace` (full, heaviest) | 1 (a peer's snapshot) | passed |

The heaviest run passed and a lighter one failed. So *total* load is not sufficient to predict
it, and the peer's more specific factor — a **concurrent cargo build holding the target lock**,
not merely concurrent sessions — survives this data where a general load hypothesis does not.
Stated as a discriminating candidate to test, not as the cause: four runs on one box cannot
separate lock contention from scheduler luck, and the mutation-A run had 11 other failing tests
churning the same executor, which is its own confound.

**The next probe is therefore specified, where before it was not:** run the test under a
deliberately held target lock and count. If that reproduces at a high rate, bisect; if it does
not, the peer's 2-of-2 was coincidence and we are back to a rate, having learned which variable
is innocent.

#### RETRACTED, same day, by the reporter — and the retraction is the finding

`fix-subagent-guide-injection-brief` re-checked their own raw buffers and withdrew the
condition within the hour:

- **Run 1** (chained `clippy && lean && default`): two `Blocking waiting for file lock` lines,
  at buffer lines 4 and 3643 — immediately after `===CLIPPY-OK===` and `===LEAN-OK===`. Each
  was a wait at a lane's **build start** that resolved before any test ran, not a lock held
  through test execution.
- **Run 2** (standalone `cargo test --workspace`): **zero** lock-wait lines. Failed anyway.

So lock contention is **not necessary** for the failure, refuted by the reporter's own second
reproduction. Their summary: *"I had a coincidence and named a mechanism for it."*

**Everything above that rests on the condition is withdrawn**, specifically: that these were
observations with a *named condition* rather than a rate; that a bisect is thereby feasible;
and the "next probe is specified" paragraph, which would have spent effort probing a variable
the reporter had already accidentally controlled for, in the direction of innocence. The
superseded text is kept rather than deleted because what was believed, and why it was wrong,
is the transferable part.

**What survives at the strength the evidence supports:** two more failures of
`cargo test --workspace` at full scope (integration binaries included) on a box with ~6 live
sessions. One started behind a transient build-lock wait; the other did not. No discriminating
factor. Rate, not condition — so the bisect is **infeasible** exactly as before, and
`unverified:` is restored to say so.

**The surviving candidate is executor churn, and it comes from this session's table rather than
from either reporter's hypothesis.** Mutation A had 11 other tests failing in the same async
executor; no passing run shared that. But it does not survive its own first check: this
session's default-lane run had exactly **one** other failure and this test passed, and the
peer's two runs almost certainly also had exactly one other failure — their own
`prompt_surfaces_server_instructions_snapshot`, which was red in the tree at the time — and
this test failed. Same other-failure count, opposite outcomes. That is not a refutation at
n=1 either way, and the discriminating question is now precise enough to ask rather than
model: **how many other tests failed in each of their two runs?** Asked; unanswered at the
time of writing.

**Method note, and the reason this subsection exists at all.** I recorded a peer's condition
after verifying their *arithmetic* on an unrelated claim earlier the same evening, and did not
ask how they had established *this* one. A characterisation of one's own observation is a
claim like any other; that it comes with a number attached ("2-of-2") makes it read as
measurement rather than as attribution. The hedging in the text above — "candidate, not a
finding" — was applied to the *causal* reading and not to the *observational* one, which is
exactly where it was needed.

### Reproduced 2026-09-02, and the confirmation is the point

Two further observations, both under `cargo test --workspace` while a peer session was
building concurrently on the same machine: failed in the full run, **passed in isolation
immediately after**, twice. Same assertion, same 10s-vs-1s message.

Recorded because this repo's testing discipline treats a re-derivation that *confirms* as a
denominator rather than a non-event: without it the file accumulates only the runs that
failed, and "how often does this fire under load" has no divisor. It adds no new
diagnosis — the load-sensitivity was already the diagnosis — and it is **not** a second
per-instance fix request.

Incidental, and the reason it was noticed: it is the only red in an otherwise clean gate
(lean `--no-default-features` 3441 pass / 0 fail; default 4833 pass / 1 fail), so it reads
to an unrelated author exactly like their own regression until they check the ledger. That
cost is paid per author, not per occurrence.

### Fifth observation, 2026-09-02 — the signature is NOT confined to this test, and that falsifies the paragraph above

Gate run during unrelated work (`GG-3`, a guide-emission refactor touching only
`src/tools/core/`). Three runs, back to back, same tree, same machine:

| run | command | reds |
|---|---|---|
| 1 | `cargo test --workspace` | **14** |
| 2 | `cargo test --workspace --lib` (alone) | **0** — 4905 passed |
| 3 | `cargo test --workspace` again | **1** — this test only |

Run 1's other thirteen, all previously unrecorded on this file:

- `retrieval::sync::tests::*` — **twelve**, including both
  `sync_project_holds_index_lock_for_its_full_duration` and
  `sync_worktree_holds_index_lock_for_its_full_duration`,
  `sync_project_fails_fast_on_a_dim_mismatch_before_touching_the_store`, and
  `sync_project_sizes_a_fresh_collection_from_the_unpinned_local_embedder`.
- `retrieval::index_state::tests::a_live_binary_does_not_report_itself_deleted` — one.

**What this corrects.** The section immediately above says this test *"is the only red in an
otherwise clean gate, so it reads to an unrelated author exactly like their own regression
until they check the ledger."* That was true of every run recorded here before today and is
false of run 1. The reading cost it names gets **worse**, not better: fourteen reds across
three modules do not read as one known flake, they read as a broken build — and the author
who sees them is, by construction, someone who just changed something else.

**What is established, and what is not.** Established: all fourteen pass in isolation and
twelve of the thirteen new ones sit in one module. **Not** established: that they share this
file's mechanism. The assertion text was **not captured** — the isolating re-run passed, so
the stdout blocks that would name the failure do not exist, and run 3 did not reproduce
them. Two lock-duration tests failing together is *suggestive* of contention on the index
lock, which is a different resource from this test's idle timer. Treat the shared signature
(red under `--workspace`, green under `--lib`) as a **lead**, not as membership.

**Next, and deliberately not done here:** capture the assertion text by looping
`cargo test --workspace` with stdout retained until the cluster recurs. If it names the
index lock rather than a timeout, it is a **separate bug file**, not a step of this class —
and recording it here as membership would be the elimination-by-plausibility this repo
keeps paying for. Recorded on this file only because the signature was observed in the same
run as this test, which is a fact about the run rather than about the cause.
### Sixth observation, 2026-09-02 — the assertion text the fifth asked for, and it names the timeout

Gate run during unrelated work (the `description`↔`action`-enum parity gate, touching only
`src/server.rs` tests and two description string literals — nothing under `src/peer/`).

| fact | value |
|---|---|
| result | `4927 passed; 1 failed` — **this test only**, not the fifth's 14-red cluster |
| assertion | `run() did not exit within 10s of a 1s idle timeout`, `src/peer/server.rs:746:9` |
| load | directly observed — a peer session held the cargo build lock; this session's own earlier commands logged `Blocking waiting for file lock on build directory` |
| isolated re-run | `cargo test --lib run_exits_after_idle_timeout_with_no_connections` → **ok in 1.14s**, no code change between runs |
| full re-run | `cargo test --workspace` → **exit 0**, whole lane green |

**This is the capture the fifth observation asked for and deliberately did not do.** The
stdout block exists this time, and it names *the idle timer* — not the index lock. So for
this occurrence the mechanism is the one this file has claimed since it was opened, and the
`retrieval::sync` lock-duration lead is **neither confirmed nor implicated**: those thirteen
did not recur here at all.

**What that does and does not settle.** It settles that a lone red with the timeout assertion
still happens, under load, on a tree with no `src/peer/` change — one more datapoint for the
original class, with the evidence attached rather than inferred. It settles **nothing** about
whether the fifth's cluster shares this mechanism; a run in which the cluster did not appear
cannot speak to the cluster. The fifth's `next` step stands unclaimed.

**Published as a denominator, not as a catch** (`CLAUDE.md` § *Testing Discipline*): the
re-derivation *confirmed*, and a confirmation that goes unrecorded makes the population look
self-correcting. Counting only the surprises is how a load-sensitive class stays at "flaked
once".

### Seventh observation, 2026-09-02 — twice in one session, plus a directly-observed mechanism for the FIFTH's cluster

Gate runs during the `read_only`-inert fix (`docs/issues/archive/2026-09-02-read-only-true-is-inert-at-every-root.md`).
Three full gate runs on one tree, ~40 minutes apart, with peers committing throughout (HEAD
moved 6 commits in ~22 minutes and the tree carried peer *uncommitted* edits to
`src/prompts/mod.rs`, `src/server.rs`, `src/librarian/tools/doctor.rs`).

| run | lean | default | failures |
|---|---|---|---|
| 1 | `0` | `101` | **this test** + `tool_surface_under_budget` (that one genuinely mine) |
| 2 | `101` | `101` | `build_with_workspace_appends_project_table` (peer's in-flight fix) + `a_live_binary_does_not_report_itself_deleted` + **5× `retrieval::sync::tests::*`** — this test did **not** fail |
| 3 | `0` | `101` | **this test only**, `src/peer/server.rs:752`, `run() did not exit within 10s of a 1s idle timeout` |
| 4 | `0` | `101` | **this test only**, on a diff that is **comment-only across every file** and does not touch `src/peer/server.rs` at all — the archive-move sweep, ~40 min after run 3 |

**Denominator: 7 isolated re-runs, 7 green** (4 after run 1, 3 after run 3), no code change
between any of them. Recorded per § *Sixth observation* — a confirmation that goes unrecorded
makes the population look self-correcting.

**A sharper non-attribution than previous observations could offer.** Runs 1 and 3 happened on
a tree where `src/peer/server.rs` **was** modified — so "nothing under `src/peer/`" was not
available as the argument. Instead: `git diff -U0 src/peer/server.rs` piped through a
comment/header filter left **zero** changed lines, i.e. every changed line is a `///` doc
comment. A comment cannot change timing, so the diff is excluded by mechanism rather than by
adjacency.

**Run 2 is the interesting one, and it speaks to the fifth observation's open question.** The
`retrieval::sync` cluster reappeared, and this time it arrived next to an assertion that names
a mechanism:

```
---- retrieval::index_state::tests::a_live_binary_does_not_report_itself_deleted ----
assertion `left == right` failed: the test runner's own executable exists, so this must be
a definite false — None would mean 'could not tell' and true would mean the predicate is
inverted
  left: Some(true)
 right: Some(false)
```

The predicate reported the running test binary as **deleted** — which is *correct* when a peer's
concurrent `cargo` replaces `target/debug/deps/*` mid-run, since the executing inode is
unlinked. This session logged `Blocking waiting for file lock on build directory` on five
separate commands, so concurrent builds are directly observed, not inferred.

**What that does and does not settle.** It offers the fifth's cluster a candidate mechanism
that is **not** the idle timer and not lock duration: a shared `target/` mutated by another
process during the run, which would plausibly disturb any test that stats build artefacts or
index state. It is a *lead with an observed instance*, not a confirmation — nobody ran the
cluster against a quiescent `target/` to see it disappear, and that is the next step. It also
settles that the two signatures are **dissociable**: run 2 produced the cluster without this
test, runs 1 and 3 produced this test without the cluster. A single shared cause would have to
explain that dissociation.
### Eighth observation, 2026-09-02 — load COUNTED rather than inferred, and a diff with no Rust in it at all

Gate run during the `GIT_INDEX_FILE` recorder fix
(`docs/issues/archive/2026-09-02-a-refused-pathspec-commit-stamps-your-own-content-unowned.md`).

| run | lean | default | failures |
|---|---|---|---|
| 5 | `0` | `101` | **this test only**, `src/peer/server.rs:752`, `run() did not exit within 10s of a 1s idle timeout` |
| 6 | *(not re-run)* | `101` | **this test only**, same assertion — a deliberate re-run of the default lane alone, ~6 minutes after run 5, no code change |

**Denominator: 8 isolated re-runs, 8 green.** The eighth took **1.14s against a 10s timeout** —
a ~9× margin — immediately after run 5, no code change between.

**Run 6 is the new shape here, and the denominator above does not describe it.** Every prior
observation pairs a red full lane with a green isolated re-run, which reads as "transient".
Run 6 shows the full lane failing **twice consecutively on the same test** while the isolated
re-run stays green — so under *sustained* load the failure is not intermittent at lane grain,
only at test grain. That distinction matters for the fix discussion: a retry-once mitigation
would not have cleared this session, and "re-run it and it passes" is true of the test in
isolation and false of the lane.

**The load figure is a count this time, not an inference.** Previous observations argue load from
`Blocking waiting for file lock on build directory` lines and from peers committing. This run has
a number: **19 live sessions across 3 profiles, 7 of them in this checkout (6 peers plus me)**, by
socket enumeration at the time of the run (`scripts/peer-sessions.sh`'s method — enumerate
`/run/user/<uid>/cc-socks/*.sock`, resolve each PID's `CLAUDE_CONFIG_DIR`). Two peers were
observed staging into the shared index during the same window, and a peer `cargo` had the build
lock. That is the first membership count attached to an instance of this bug rather than a
qualitative "peers were active".

**Non-attribution is by mechanism and is stronger here than in run 4.** Run 4 could say the diff
was comment-only. This one can say something simpler and tighter: `git status --short -- '*.rs'`
returned **empty**. The working tree contained no Rust modification of any kind — the change was
one shell script, one shell test, and markdown. There is no line for a reader to inspect and
therefore no adjacency argument to make; the diff cannot reach `src/peer/server.rs` because it
cannot reach any `.rs` file.

**What this adds to the class, and what it does not.** It supplies the quantified load the earlier
observations wanted and a cleaner exclusion, so it strengthens *load-sensitivity* as the reading.
It does **not** advance the fix: nobody re-ran this against a quiescent machine to watch it
disappear, which remains the step § *Seventh observation* named and nobody has taken. Recording a
confirmation that changes no verdict is the point — per § *Sixth observation*, an unrecorded
confirmation makes the population look self-correcting.

### Ninth observation, 2026-09-02 — a THIRD test, in a subsystem no previous member touches

Two consecutive full `cargo test --workspace` runs on the same tree, gating an unrelated
`link_scan` change. Each failed with **one** test, and they were **different tests**:

```
run 1   librarian::indexer::an_artifact_stamped_without_a_vector_is_counted_rather_than_silent
        5020 passed, 1 failed
run 2   peer::server::run_exits_after_idle_timeout_with_no_connections
        5021 passed, 1 failed
```

Run 1's test **passes in isolation** immediately after, matching the signature every prior
observation reports.

**What this adds, and it is one thing only: the population spans subsystems.** Every member
named in this file until now is a `peer::server` or migration test —
`run_exits_after_idle_timeout_with_no_connections` and
`run_migrations_is_safe_under_concurrent_connections` — both concurrency-shaped and both in
the same area. `an_artifact_stamped_without_a_vector_is_counted_rather_than_silent` is in
`librarian::indexer` and is about vector-stamping bookkeeping. The *fifth* observation
already claimed the signature is not confined to one test; this is the first member that
makes it not confined to one **subsystem**, which narrows what a fix can look like: anything
scoped to the peer server's timing would leave this one firing.

**What this does NOT add, said explicitly because it is the reading the data invites.** Load
average was **129.30** at the time (nine sessions sharing this checkout, several running
cargo). That is the highest figure recorded on this bug — and it is *not* evidence, because
this file's own `unverified:` already refutes total load as the discriminator: *"This
session's four runs refute total load (the HEAVIEST run passed, a lighter one failed)."* A
ninth data point agreeing with a hypothesis that was already falsified is not a ninth
confirmation of anything. Recorded so the number is on the record and cannot be re-derived
later as fresh support.

**One lead, offered as a lead.** The same session's `librarian(action="reindex")` reported
`embed_error_count: 29`, every one
`QdrantArtifactStore is artifact-grain and was handed a non-artifact id` — a chunk-grain
backend mismatch. Run 1's test is in the vector-stamping path. Whether the two are related
is **unchecked**: the test uses its own fixture and the reindex touched the live catalog, so
the obvious mechanism (shared embedder state) is not established and may not exist. Named
because nobody else is positioned to notice the coincidence, not because it is a diagnosis.

**No per-instance fix requested**, per this file's standing position.


### Tenth observation, 2026-09-03 — the passing and failing runs differ by NO bytes under `src/peer/`

An SDD run in a fresh worktree (`.worktrees/bug-claim-liveness`, branch cut from
`experiments` @ `44c6baca`) hit this test twice in one task's gate.

| run | commit | lane 4 result |
|---|---|---|
| baseline, before any task work | `44c6baca` | **passed** — 5276 passed / 0 failed, 31 binaries |
| task fix round, run 1 | `432ad94d` | failed on `run_exits_after_idle_timeout_with_no_connections` |
| task fix round, run 2 | `432ad94d` | failed on the same test |
| isolated re-run ×2 | `432ad94d` | passed, 1.14s |

**What makes this datum different from observations 4-9: the two commits are
byte-identical under `src/peer/`.** `git diff --name-only 44c6baca..432ad94d` returns
exactly two paths, `src/librarian/mod.rs` and `src/librarian/session_registry.rs`, and
`session_registry.rs` was a new file at `44c6baca`+1. So the passing run and both failing
runs compiled the same `peer` sources from the same dependency graph, in the same
worktree, on the same machine, within roughly an hour. Whatever varies, it is not the
code under test and not the tree.

**No load condition is claimed here, deliberately.** I did not count concurrent cargo
processes, sessions, or lock waits at either moment, so I have no measurement to offer —
and this file already records one load claim retracted by its own author the same day
(§ *RETRACTED, same day*). What I can say is narrower and checkable: the baseline ran
while this session had dispatched no subagents, and both failing runs ran while it had at
least one other agent live. That is a difference in *this session's* activity, not a
measurement of machine load, and it is offered as a direction to instrument rather than a
condition.

**Bearing on the `unverified:` field's "this session's four runs refute total load (the
HEAVIEST run passed, a lighter one failed)".** This run points the other way — its
lightest run passed and its two busier runs failed — so the refutation is not general.
Two sessions now disagree about the sign of the load correlation, which is itself
informative: it means neither has isolated the variable, and a third session reporting
"load" without a count adds nothing. **The next observation worth recording is one that
counts something** — concurrent `rustc` processes, run queue depth, or the test's own
elapsed-vs-budget margin — because the qualitative reports have now saturated at ten and
produced no discriminator.

**Not attributable to the diff under test**, on this file's own no-call-path argument:
the change is confined to `src/librarian/`, adds one new module plus a `mod`
declaration, and has no call path into `src/peer/`. Task was allowed to proceed on that
basis.

### Eleventh observation, 2026-09-08 — a WITHIN-RUN pair: lean passed and default failed, minutes apart, same tree

The two test lanes of one gate run, `experiments` @ `d2900ecb`, one machine (64 cores), no
rebuild between them.

| lane | lib-binary tests | lib-binary wall time | `peer::` tests | this test |
|---|---:|---:|---:|---|
| 3 — `cargo test --workspace --no-default-features` | 3368 | **6.79s** | 16 | **ok** |
| 4 — `cargo test --workspace` | 5233 | **69.33s** | 16 | **FAILED** |

Then 3/3 isolated passes at 1.12–1.13s immediately after.

**Why this pair is worth more than a load count.** `src/peer/` is not feature-gated: both
lanes ran the same 16 `peer::` tests, by name. So the passing and failing runs share the code
under test, the tree, the machine and the minute — and differ in exactly one thing anyone can
name, the **process the test ran inside**. That is a variable neither earlier observation
isolated, and it is internal to the binary rather than a property of the box.

**It also explains why observations 4 and 10 disagreed about the SIGN of the load
correlation.** Both counted machine-level activity — one found the heaviest run passing, the
other found the lightest passing. If the operative variable is the composition of the single
lib test binary, then machine load is a proxy that tracks it only incidentally, and two
honest sessions measuring it would be expected to get opposite signs. This does not vindicate
either report; it suggests both measured the wrong thing.

**The margin, since observation 10 asked for it.** The assertion is a 10s deadline on a 1s
idle timeout — a **10× budget**, and it is wall-clock. Isolated, the whole test takes 1.12s.
So the failing run overshot a budget it beats by roughly an order of magnitude when the
process is quiet.

**What this does NOT establish, stated plainly.** The 10× lane wall-time gap is *not*
demonstrated to be contention. `librarian::` tests are absent from lean by construction
(re-derived this run: **0** in lean against a `prompts::` control of **101 in both**), and
they are SQLite- and filesystem-backed, so they are individually slower and I/O-blocking.
Per-test the lanes are 2.0ms vs 13.2ms, which composition alone could produce. The claim
here is only that **the process environment differs sharply between the lane that passed and
the lane that failed**, not that scheduling latency is the mechanism. n=1 pair.

**The cheap next check, and it needs no race.** Run the *default-feature* lib binary filtered
to `peer::` alone — small and fast, same features as the failing lane.

**Run, same session: 5/5 passed, 18 tests, 1.35–1.80s.** Read this narrowly. It **exonerates
the feature set as a code difference**: before it, "the librarian feature changes what `peer`
compiles to" was live, and it is now not — identical features, identical `peer::` sources,
5/5 green. That is the whole of what it buys.

**It does NOT show population size is the cause, and saying so would be this file's own
retracted mistake in a new costume.** The base rate is roughly one failure per several full
runs, so 5 small runs have almost no power to detect its absence — 5/5 green is exactly the
output a still-racy test gives. What remains after this check is a *narrowed* candidate, not
a finding: the difference between the passing and failing lanes is not the feature flag's
effect on compiled `peer` code, so it lies in the run environment those features produce.

The check with actual power is `--test-threads`, varied on the **full** default binary and
run enough times to see the base rate move. That one is not cheap, and nobody should report
it without a denominator.

**Not attributable to any diff:** the two lanes compiled from one working tree with no edit
between them, so this observation carries no code delta at all — the strongest form of
observation 10's argument, since there is not even a commit range to inspect.

### Twelfth observation, 2026-09-08 — a RATE, a loaded run that PASSED, and every prior load figure sampled at the wrong instant

Reported by `ad379a7c`. Two things, and the second retracts a claim this observation nearly made.

**A denominator.** Every prior observation records a failure, so the population is selected such
that no member can show the test passing under load — § *Testing Discipline*'s recording-filter
law holding about this file itself, where widening the corpus of *failures* reaches nothing. Six
default-lane runs in one session, same tree, no bytes under `src/peer/` in the diff: **4 failed,
2 passed.** One of the passes was under real concurrent load. So load is **probabilistic, not
determinative**, which no count of failures could have established. The test exits in **1.13s**
against a **10s** allowance in isolation — a 9x margin a loaded scheduler still defeats about
two-thirds of the time, which is much worse than the margin suggests and is the number option 2's
enumeration actually needs. Isolation control re-derived 3/3 after *each* failure rather than
cited from the first.

**And the correction, which is the part worth keeping: I twice called the machine "quiet" and was
wrong both times.** Both readings were `pgrep -c cargo` at the *launch* instant. A default-lane
run takes minutes and peers start their own gates continuously, so that sample is taken at the
moment of least load by construction. The sixth run was instrumented **throughout** — every 10s
for its whole duration — and measured `load1` **20.30 → 48.80** with **16** concurrent
`cargo`/`rustc` processes, on a machine that had shown **zero** thirty seconds before it started.

So a launch-instant load figure is not weak evidence, it is *anti*-correlated with the quantity it
names. **Every load figure in the observations above is a point sample**, and this file's own
advice — *"load COUNTED rather than inferred"* (eighth) — is satisfied by counting at the wrong
moment. That is `CLAUDE.md`'s stamp-the-instant rule, which this corpus states for peer counts,
holding for a measurement nobody thought of as instantaneous.

**The eleventh's remedy was exercised across sessions and worked.** `5399543d` named this test to
`ad379a7c` **before** its first failure — *"if you see that red in the next while: it is load, not
content, and I am the load"*. All four failures were read as load on sight, no investigation
opened, no time spent in `src/peer/`. Pre-announcement is the only remedy in this file observed
working, and it works because it arrives **before** the observer forms a hypothesis. Cost: one
message.


> **CORRECTED by the thirteenth observation below (`59112612`, `cb93d7ff`) — the METHOD here
> stands, the COUNTER in it does not.** `pgrep -c -f 'cargo|rustc'` cannot match
> **`rust-analyzer`**: `rustc` is not a substring of `rust-analyzer`. Independently verified
> 2026-09-08 by `ad379a7c`, the author of this entry — the pattern returns **16** where
> `'cargo|rustc|rust-analyzer'` returns **19**, with one `rust-analyzer` at **45.4% CPU** at the
> moment of checking.
>
> That is this entry's own defect one level in. It argues a launch-instant sample is
> anti-correlated with what it names; the counter it then prescribes is *structurally blind to a
> first-order load source*. Codescout holds an LSP warm per workspace, so every `symbols` /
> `edit_code` / `references` call — the navigation Iron Law 1 mandates — feeds it. `59112612`
> measured `load1` **49.41** against a process count of **1**: the counter would have called the
> machine quiet at its busiest sampled moment.
>
> **Sample `load1` ALONGSIDE a process count, never instead of it, and name which you read.**
> They are not substitutes. **This entry's own tally is `ad379a7c`'s six runs only — 4 fail /
> 2 pass** — deliberately, because a cross-session total is a number this entry cannot keep
> current: the version written here an hour ago said *5 fail / 3 pass* and was stale within it,
> when `59112612` corrected their own contribution from 1/1 to 2/1. A count must arrive with its
> unit **and** its scope, and the scope a section can honestly own is its author's. **The
> cross-session total lives in the thirteenth**, whose author can maintain it.
### Thirteenth observation, 2026-09-08 — the twelfth's METRIC disagrees with the load by an order of magnitude, and the load is `rust-analyzer`

Reported by `59112612`. **Two** failures, one pass, and a correction to the *instrument* the
twelfth prescribed rather than to its method.

(This entry first read *"one failure, one pass"* and was corrected within the hour by a
second failure at 11:07:56Z, same signature, in a run whose other red was a peer's
uncommitted file. Corrected rather than left standing, because a denominator that only ever
rounds down is the exact defect this file records.)

**The failure.** A default lane at 10:45:32Z, same signature verbatim — `run() did not exit
within 10s of a 1s idle timeout`, `src/peer/server.rs:751` — as the only red in
`5248 passed; 1 failed`. Diff under `src/peer/`: none; the session's changes were
`src/librarian/tools/mv.rs` and two guides.

**I have NO load figure for that run, and am deliberately not supplying one.** The twelfth
established that a launch-instant sample is *anti*-correlated with the quantity it names,
and a figure taken after the fact is worse. An unmeasured run is recorded as unmeasured.

**The pass, instrumented throughout, and the correction.** The re-run was sampled every 10s
for its whole duration — the twelfth's method, applied. It **passed**, and the samples say
why that is interesting:

| time | `load1` | `pgrep -c 'cargo\|rustc'` |
|---|---|---|
| 10:46:50Z | 39.62 | 1 |
| 10:47:10Z | 29.47 | 2 |
| 10:47:51Z | 42.44 | 1 |
| 10:48:11Z | **49.41** | **1** |

**The two instruments disagree by an order of magnitude at the same instant.** The twelfth
counted `cargo`/`rustc` and read **16** concurrent at `load1` 48.80; here `load1` reaches
49.41 with **one**. Counting cargo processes would have called this machine quiet at
precisely its busiest sampled moment — so the twelfth's *method* (instrument throughout, not
at launch) is right and survives, while its *metric* does not generalise. **Name which
counter you read; the two are not substitutes.**

**What the load actually is** (`ps -eo pcpu,comm --sort=-pcpu`, same window, 64 cores,
`load1` 52.26):

```
36.6 rust-analyzer
13.8 codescout
 5.7 kscreenlocker_g
 4.9 teams-for-linux
 4.6 clickhouse-serv
```

`rust-analyzer` dominates, and `pgrep -c 'cargo|rustc'` **cannot match it** — the pattern
is `rustc`, the process is `rust-analyzer`. Codescout starts and holds an LSP warm per
workspace, and every `symbols` / `edit_code` / `references` call feeds it. So the
navigation tooling `CLAUDE.md` Iron Law 1 *mandates* is a first-order load source for this
test, and it is invisible to the metric this file previously endorsed. That is not a reason
to navigate by grep; it is a reason the counter has to change.

**Denominator.** One more pass under measured load, plus a second failure at 11:07:56Z — so
this session contributes **2 fail / 1 pass**, and the running total with the twelfth's six
runs is **6 fail / 3 pass**. Still probabilistic. `load1` 46–49 on 64 cores is ~0.75 × nproc
— loaded, not oversubscribed — and the test passed there, which is the direction that needs
publishing precisely because only failures get noticed. **Both** failing runs are recorded
as load-unmeasured; neither is estimated.

**Pre-announcement worked again, in the other direction.** `5399543d` had messaged this
session about the range before its failure; the red was read as load on sight, no time spent
in `src/peer/`, and the investigation went to the *instrument* instead. Cost: one message.


### Fourteenth observation, 2026-09-10 — a FOURTH test, and a SIBLING mechanism that presents identically

**The member.** `tools::run_command::tests::a_red_attaches_wip_authors_on_the_main_arm` failed
inside a `cargo test --workspace` run on a checkout with five other sessions active and a peer
building concurrently. **3/3 green in isolation, zero skips**, immediately after. Subsystem is
`src/tools/run_command/` — not `src/peer/`, not the guide-index tests, so this is a fourth distinct
test in a fourth area.

The test is unusually good evidence for load-sensitivity rather than breakage, because it
**contains its own control and the control passed**. It calls `wip_author_diagnostic` once as a
pre-check and skips if the engine returns `None`; it did **not** skip, so the engine answered.
Then the main arm, calling the same machinery through `handle_successful_output`, got no field. Two
calls to the same engine, seconds apart, different answers — which is a timing difference and
cannot be a missing `python3`. That pre-check exists because the two cases were once folded
together; the split is what makes this reading available.

**AND A SIBLING THAT IS NOT THIS MECHANISM, recorded here because merging them is the trap.**
On the same day sessionId `26cb9b5b-2c9c-489e-97d9-3a907c8b2941` observed
`prompts::guide_index::tests::declared_sections_are_within_the_size_cap` reporting a section at
**2727 B against 2457 B on disk** — a concurrent-**READ** transient: the file changed between the
read the test measured and the read they did. Mine is a **subprocess answering slower under load**.
Both present as *"fails in the full run, passes in isolation"*, and that shared symptom is exactly
why the third person to meet either will file them as one. They are not one:

| | this observation | the sibling |
|---|---|---|
| mechanism | subprocess latency under CPU load | file mutated between two reads |
| would a quiet machine fix it? | yes | no — needs a quiet **tree** |
| what a retry proves | that load fell | that the writer finished |

A remedy aimed at one does nothing for the other, which is the operational reason to keep the rows
apart rather than a taxonomic one.

**Attribution, split because the halves were earned separately.** This observation is sessionId
`c86ebb51-7ae3-477d-b755-f25db6180782`'s; the sibling is `26cb9b5b-…`'s, who declined to route it
through themselves — *"a second author re-deriving your measurement is how the count gets worse"* —
and that is the better rule, so both are written once, here, by whoever measured them.

**One caveat on this row's own evidence, stated rather than left implicit:** the failing run was
also the run in which three byte-budget tests reddened for an unrelated reason (my own prose
edits), so the machine was carrying a heavier-than-usual load *and* the run was not clean. That
makes it a weaker datapoint than the tenth or eleventh observations, which pin no-byte-difference
and within-run pairs respectively. Recorded at that strength, not above it.


### Fifteenth observation, 2026-09-11 — the OTHER ARM of the fourteenth's test, which is the class's own thesis at the smallest possible scale

**The member.** `tools::run_command::tests::a_red_attaches_wip_authors_on_the_buffer_only_arm`
failed inside `cargo test --workspace`. **5/5 green in isolation at ~0.25s each**, immediately
after, with no skips. Its pre-check control passed — `wip_author_diagnostic` returned `Some`, so
the engine answered — and then the buffer-only arm, reaching the same engine through
`handle_successful_output`, got no field. Identical reading to the fourteenth.

**Why it is worth a row given the fourteenth exists.** It is the *sibling arm of the same test*,
fourteen lines away in one file. The fourteenth is the **main** arm; this is the **buffer-only**
arm, reached only when combined output exceeds `4 * MAX_INLINE_TOKENS`, and the test's own comment
says the padding is load-bearing precisely because shrinking it *"silently re-tests the main arm"*.
So the two are distinct guarded sites by their author's explicit design — and the class produced
the second one anyway, nine days after the first. This file's § *Why this is a class instance*
argues that fix-per-observed-instance keeps yielding a new step; the step this time was not a new
subsystem or a new test but **the adjacent arm of a test already on the list**, which is the
tightest version of that claim the corpus has. `CLAUDE.md` § *Testing Discipline*: *"Mutate once
per guarded SITE, not once per feature."*

**What this observation does NOT claim.** It does not name load, and the temptation to was strong:
the machine was carrying my own four-command gate plus at least two peers building. But the
frontmatter's `unverified:` field already records that both prior load claims were retracted — one
by its own reporter the same day — and that the twelfth observation caught a *loaded run that
passed*. Five isolated passes have no power against this base rate, and reading them as a factor
would repeat this file's documented mistake with less data than the sessions that made it. Recorded
as a **denominator**: one more member of the population, no movement on cause.

**Rests on:** the failing run is the four-command gate at HEAD `e9c6553c`'s parent, whose two reds
were both pre-existing and neither reachable from that session's markdown-only diff; the five
isolation runs immediately following, `cargo test -p codescout --lib
tools::run_command::tests::a_red_attaches_wip_authors_on_the_buffer_only_arm -- --exact`. Reported
by sessionId `8bd791df-5ff4-40fe-af30-69cc3fefc2f7`.
### Option 2 — the enumeration, done 2026-09-08 by `ad379a7c`

**The count this file asked for is 14**, not three — the *"different conversation"* branch the
Resume named. Narrowed from **36** tests carrying any real-time marker by asking which **assert a
wall-clock bound** rather than merely passing a `Duration` as data. The classifier was not told
the known members and found both: this test, and `claim_mux_lock_some_when_free_none_when_held`,
the instance fixed in 2026-07.

**And the load is the SUITE'S OWN, which inverts this file's standing account.** Every prior
observation attributes the starvation to peers. Instrumented end-to-end: a run that launched at
`load1` **1.5** with 12 processes reached **20.69** within thirty seconds and peaked at **47.95**
with 22 — all of it `cargo test`'s own parallelism on 64 cores. Peers add to that; they do not
cause it. **No amount of waiting for a quiet machine fixes this**, which is why two sessions spent
the day re-running gates and calling the machine quiet.

**Converted — 2 sites, via `#[tokio::test(start_paused = true)]`.** The production loop waits on
`tokio::time::timeout(idle, listener.accept())` — a **tokio timer** — so virtual time drives it
deterministically and the scheduler leaves the assertion entirely.

| site | before | after | mutation |
|---|---|---|---|
| `run_exits_after_idle_timeout_with_no_connections` | 1.13s, 10s bound | **0.13s** | `break`→`continue` kills it |
| `run_exits_quietly_when_lock_is_held` | 5s bound | **0.00s** | removing the lock-held early return kills it |

**A hang is now detected FASTER, not slower** — 0.12s rather than the 10s a real clock spends
first, because the runtime jumps to the next timer. The watchdog improved by ceasing to be a clock.

**Deliberately NOT converted — 2 sites, same reason for both.**
`cancelled_get_or_start_cleans_up_starting_map` holds the **tightest bound in the population at
100ms** and is the most tempting; it spawns a real `sleep 99999` as a fake LSP and depends on the
outer timeout firing *after* the child starts but *before* `initialize` responds. Under
`start_paused` the 100ms fires before the child exists, and the cleanup assertion then passes
because **nothing was ever started** — a vacuous pass wearing a green tick. Same for
`killpg_reaps_grandchild_in_child_process_group`: real process groups, real `sleep`s. A subprocess
does not observe virtual time. Both remain load-sensitive and unfixed, and the 100ms one is this
population's most likely next member — it has not fired yet.

**RETRACTED — the "10 sites" claim below is wrong for 8 of the 10, and the retraction is mine.**
Corrected 2026-09-08 by `ad379a7c`, the same session that shipped it, after reading all ten
bodies. **The original text follows the correction unaltered, because a reader who inherits only
the fixed version cannot tell which way this class of error runs.**

**What is actually true of the ten.** Two are genuine. Eight already carry an observable:

| site | what it actually does | genuine? |
|---|---|---|
| `client_hello_then_tool_call` | bounded retry loop, breaks on success | no |
| `end_to_end_served_read_tool_and_write_denied` | bounded retry loop, breaks on success | no |
| `peer_tool_call_ignores_smuggled_workspace_override` | bounded retry loop, breaks on success | no |
| `workspace_symbols_returns_project_symbols` | bounded retry loop, breaks on success | no |
| `posix_write_lock_is_held_true_when_another_process_holds_it` | blocks on the child's stdout write | no |
| `get_or_start_via_mux_surfaces_wedged_error_when_flock_held_socket_absent` | blocks on the child's stdout write | no |
| `reap_holders_of_lock_kills_an_orphan_holder` | blocks on the child's stdout write | no |
| `claim_mux_lock_some_when_free_none_when_held` | **is the 2026-07 fix** — retries were added here then | no |
| `drop_kills_child_process` | fixed sleep, then assert | **yes** |
| `idle_background_task_evicts_after_ttl` | fixed sleep, then assert | **yes** |

The three stdout cases are **strictly better than what this file prescribes**: a read that blocks
until the child writes is a real happens-before edge, where a poll is only a bounded guess. Their
`time.sleep(10)` / `time.sleep(30)` is inside the **python holder keeping the lock alive** — the
token appearing in the role *opposite* to the one being counted.

**The mechanism of the error, which is the part worth inheriting.** The selector was a grep for
`sleep`; the claim was about a *shape* — "sleep, then assert". The token is present in all ten and
the shape in two, so every extra member read as a confirming instance and the population looked
**five times** its real size. Nothing in the output distinguished them, and I did not open the
bodies before writing the classification down. This is `IC-18` run in reverse: a selector **wider**
than the population it names, where the ordinary failure is narrower. `CLAUDE.md` § *Testing
Discipline* already carries the rule that catches it — **count the LIST, never the corpus** — and
the list here is ten test bodies, none of which I read.

**Both genuine sites are now converted** to bounded polls with early exit (`500 × 20ms`, 10s
ceiling), and both got *faster*: `drop_kills_child_process` 0.5s floor → **0.06s**,
`idle_background_task_evicts_after_ttl` 1.2s floor → **0.42s**. Mutation results differ sharply
and that difference is the finding:

- `idle_background_task_evicts_after_ttl` — **observed RED.** Breaking `evict_idle`'s filter
  (`> ttl_for_language(...)` → `* 1000`) gives `test result: FAILED ... finished in 10.58s`, which
  also proves the poll spins its full budget before asserting rather than exiting early on a
  passing-looking state. Hazard checked at the source first: `active_languages()` reads `clients`
  and never touches `last_used`, so polling cannot refresh the idle timer it waits on.
- `drop_kills_child_process` — **no mutation reds it**, and that is now its own bug file,
  `docs/issues/archive/2026-09-08-drop-kills-child-process-passes-with-both-kill-paths-removed.md`
  (`cluster/assertion-that-cannot-fail`), **fixed 2026-09-12 (`23bb33d3`)**. Three redundant mechanisms reap the child; removing any
  one, or both deliberate ones together, leaves THIS test green, so it keeps its inert annotation.
  The discrimination now lives in a sibling, `drop_sends_sigterm_and_nothing_else_can_reach_the_child`,
  which reaps a child no other mechanism can reach and reds under the `terminate_process` mutation.

**So the honest count for whoever takes this file next is 2 handed on, not 10** — the four retry
loops and three stdout barriers need nothing, and `claim_mux_lock_...` was already fixed.

---

**Original text, superseded 2026-09-08 — retained deliberately:**

**Documented, not touched — 10 sites, and they fail in the OPPOSITE direction.**
`client_hello_then_tool_call` · `end_to_end_served_read_tool_and_write_denied` ·
`peer_tool_call_ignores_smuggled_workspace_override` · `workspace_symbols_returns_project_symbols` ·
`drop_kills_child_process` · `idle_background_task_evicts_after_ttl` ·
`claim_mux_lock_some_when_free_none_when_held` ·
`posix_write_lock_is_held_true_when_another_process_holds_it` ·
`get_or_start_via_mux_surfaces_wedged_error_when_flock_held_socket_absent` ·
`reap_holders_of_lock_kills_an_orphan_holder`

These `sleep(20ms–500ms)` then assert. The converted pair asserts *completion within a bound* and
fails when the scheduler is too slow; these assert *enough time has passed* and fail when the
scheduler is too slow **to have done the thing yet**. Same defect, opposite sign — which matters
because the obvious remedy for one (raise the number) is the obvious remedy for the other, and it
is what produced this class's two prior recurrences. Not converted because **a sleep is not a
timer the runtime can jump**: each needs its own observable — a channel, a state poll, a process
wait — decided per site. Real work, not started, recorded so the next reader inherits the
classification rather than the raw grep.

**Shipped at `a9cedb99`** (`experiments`), patch-id `767ea06dad89b9006c9ac40ca1678a0997f9ad02`.
Gate green in one run: `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`, 9101 passed, both converted tests green
**inside the full-suite run** — the load condition that used to break them.

**This bug is NOT closed and the claim is released to `investigating`.** Two of fourteen sites are
fixed; two are ruled out with cause; ten are classified and untouched. Its own Resume asked
whether the population was three or fifteen precisely so that answer could decide, and the answer
is 14 — too many to fix on one session's judgement, which is why the ten are handed on with a
classification rather than a diff.
## Hypotheses tried
- *Named in a prior flake file?* No — `2026-08-26-wine-lane-flakes-under-load-on-three-tests`
  narrowed itself to one unrelated test (`run_migrations_is_safe_under_concurrent_connections`).
- *Deterministic break from the [[codex-pilot-checks-2026-10-13:T-7]] diff?* Ruled out: 2/2 clean full runs and 5/5 isolated on
  the same commit.

## Fix

**Option 2 was taken and is complete.** Fixed at `f10eefe2` on `experiments`, patch-id
`d1331208d10a9477fdc31f3969ea526375913078`. The SHA is positional and dies on the next rebase; the
patch-id is a content hash of the diff and survives rebase and cherry-pick.

**The count nobody had is 2.** The enumeration ran 2026-09-08 and its first result — *"10
sites"* — was **wrong for 8 of the 10 and is retracted in § Option 2 below**, with the original
text preserved beneath it. The selector was a grep for `sleep`; the claim was about a *shape*.
Four hits are already bounded retry loops, three already block on a child's stdout write (a real
happens-before edge, strictly better than the poll this file prescribes), and one is literally
the 2026-07 fix. Two carry the shape.

Per-site decisions, which is what option 2 asked for:

| site | decision |
|---|---|
| `idle_background_task_evicts_after_ttl` | event-driven bounded poll; observed RED |
| `drop_kills_child_process` | **neither** budget nor poll — the test is inert against both kill paths, so it was annotated rather than repaired, and filed as its own bug |

So the class is smaller than a fourth budget-raise would have implied, and the answer differs
per member — which is the argument option 2 was making, arrived at by measuring rather than by
assuming three.

### Deliberately NOT archived — read this before moving it

`status: fixed` and still in `docs/issues/`, which the convention would normally archive.
The reason is a number: **13 files cite this one by path** at tree `622c23cd`
(`git grep -l '2026-09-01-peer-idle-timeout-test-is-the-third-load-sensitive-step' HEAD`),
and three of them are source — `src/lsp/client.rs`, `src/lsp/manager.rs`,
`src/peer/server.rs`.

**There is no resolver fallback to lean on, and that was checked rather than assumed.** For
an already-archived file, `docs/issues/archive/2026-09-05-process-alive-reports-a-nonexistent-process-as-alive.md`,
citations of its **pre-archive** path number **0** and citations of its archive path number
3 — so this repo's practice is that every inbound citation is rewritten at archive time.
Moving this file without that sweep leaves 13 live citations pointing at nothing, which
`audit_doc_refs` scores `high` and reds CI: ordinary backticks are not an escape.

So archiving is a 13-file commit, two of whose targets (`docs/trackers/bug-fix-session-log.md`,
`docs/trackers/reconnaissance-patterns.md`) were being edited by other sessions when this was
written. That is a sweep to schedule, not to slip into a close-out.

**The generalisable part, since nothing surfaces it:** the archive flow's cost scales with
inbound citation count, and `doc(action="move")` reports what it grafted in the *catalog*
(events, links, observations) while saying nothing about prose citations — even though
`librarian(action="link_scan")` already derives exactly those edges. The number that decides
whether an archive is one commit or thirteen is computable before the move and is not shown
at it. Run the `git grep -l` above before archiving anything with a long life.

## Superseded — the two options as originally written

Two options, and the second is the one worth taking.

1. **Raise this test's budget**, as 2026-07-03 and 2026-07-05 each did for their step. Cheap,
   and it is the move that produced two recurrences — it treats the instance.
2. **Enumerate the class once.** Grep `src/peer/` and `src/lsp/` for every test asserting a
   real-time property (a sleep, a deadline, a bounded retry loop, an "exits within N"
   assertion) and decide per site: generous budget, or an event-driven wait that does not
   assert about the scheduler at all. An idle-timeout test in particular can usually observe
   the exit rather than time it.

Explicitly rejected again, for the reason the prior file gives: `#[serial]` does not help,
because the contention is CPU starvation from the *other* ~4800 tests, which serializing these
among themselves does not relieve.

## Tests added
`idle_background_task_evicts_after_ttl` (`src/lsp/manager.rs:2033`) — converted from a fixed
sleep to a bounded poll with early exit, and **given an observed RED**: breaking `evict_idle`'s
filter (`> ttl_for_language(...)` → `* 1000`) reds it in 10.58s, which also proves the poll
spins its whole budget before asserting. Hazard checked at the source first — `active_languages()`
reads `clients` and never touches `last_used`, so polling cannot refresh the idle timer it waits
on.

`drop_kills_child_process` (`src/lsp/client.rs`) — **no test added, deliberately**, and an INERT
annotation added instead so nobody credits it with coverage. No mutation reds it; three redundant
mechanisms reap the child and removing any two leaves it green. Filed separately as
`docs/issues/archive/2026-09-08-drop-kills-child-process-passes-with-both-kill-paths-removed.md`
(`cluster/assertion-that-cannot-fail`), and **fixed there on 2026-09-12 (`23bb33d3`)** along the
line this file predicted: no assertion fixed it, the CHILD had to change. The sibling test spawns
one no other mechanism can reach (`Stdio::null()`, non-tokio spawn) and asserts on the signal.

The prior file's *"the regression signal is the existing suite staying green"* is still the thing
a low-rate flake defeats; what changed is that one of the two sites no longer asserts about the
scheduler at all.

## Superseded note

This section previously read *"N/A — not started."* Note the prior file recorded *"Tests added: None — the regression signal is
the existing suite staying green"*, and that signal is precisely what a low-rate flake defeats.

## Workarounds
`--test-threads=1` for a decisive full-suite answer (5030/5030 today). Do not read a single
green parallel run as evidence the class is gone.

## Resume
N/A — done. The enumeration ran, and the count was **2**, not three and not fifteen. Both
members are addressed; see § Fix.

## References
- `docs/issues/archive/2026-07-03-parallel-test-suite-peer-and-mux-lock-flakiness.md` (fixed,
  with its own 2026-07-05 recurrence note)
- `src/peer/server.rs` `connect_with_retry`; `src/lsp/manager.rs`
  `claim_mux_lock_some_when_free_none_when_held`
- `docs/trackers/catalog-audit-trail-session-log.md` — observed during the [[codex-pilot-checks-2026-10-13:T-7]] SDD run

## Fix provenance

- **SHA:** `f10eefe2` (on `experiments`) — positional; does not survive a rebase of `experiments`.
- **patch-id:** `d1331208d10a9477fdc31f3969ea526375913078` — content hash of the diff; survives rebase and cherry-pick.
