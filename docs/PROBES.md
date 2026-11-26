---
kind: tracker
status: active
tags: ["probes", "measurement", "instruments"]
title: PROBES — the measurement instruments in this repo
---

# PROBES — the measurement instruments in this repo

A single-page index of everything that **measures** this project: standalone scripts,
built-in `librarian` scan actions, and skill-driven analyses. Use it when you are about to
answer a question with a number and want to know whether an instrument already exists.

This page is the index, not the spec — follow the links for each probe's own
documentation. Sibling of [`TAXONOMY.md`](TAXONOMY.md), which indexes ID prefixes rather
than instruments.

Probes that have moved live as entries in the `probes` collection of a box. The index of
those, from every box: `codescout box find "Measures" --tag probe`. Each row gives the
question the probe answers, its box and its first line of what it measures.

## Start here — which instrument answers my question?

Before you write a one-off script that parses `git log`, `.codescout/usage.db` or a transcript,
find your question in this table. If no row fits, say so in your answer, and add the probe
(§ *Adding a probe*) instead of leaving a scratch script behind. The cell for each instrument,
further down, holds its blind spots. Read it before you quote a number.

| Question | Instrument |
|---|---|
| A question that a script answers (agent errors, tool timing, gate pool, hooks, provenance, retrieval, language server, ledger health) | A probe entry: `codescout box quality/probes list`, or `codescout box find "<words>" --tag probe` over every box |
| When was a law, or another anchored entry, edited through a box verb, and were its anchors stale? | `sqlite3 -readonly .codescout/usage.db "select called_at, json_extract(input_json,'$.entry.status_from'), json_extract(input_json,'$.entry.anchors_before') from tool_calls where tool_name='call:box' and json_extract(input_json,'$.entry.kind')='law'"`. Since 2026-11-26 a `call:box` row of `edit`, `now`, `reaffirm`, `close` or `supersede` on an entry of a kind its box anchors holds an `entry` object in `input_json`: `kind`, `status_from`, `status_to`, `anchors_before`, `anchors_after` (each anchor state is `none`, `fresh` or `stale`). Blind spots: earlier rows have no object; the entry is read just before the verb runs, so a peer's write in that moment can make `status_from` stale; an edit made with `edit_file` or outside codescout has no object (the `edit_file` row names the path); `add` has none; the key-less root form (`codescout box edit <entry>`) has none; `supersede` records only its first `<old>`, and only when that decision is in the box typed; the entry is found in the row's arguments, which keep 1,000 characters each and the first 64 |
| Are the docs and the catalog healthy? | `librarian(action="audit_doc_refs")`; `librarian(action="doctor")`; `cargo test --test doc_tool_refs` |
| Is the semantic index complete? | `index(action="verify")` |
| What did a past session cost or do? | the `claude-traces` and `analyze-usage` skills |
| How fast are the derived-index readers, and how many cold checkouts fit in one umbrella call? | `CODESCOUT_MEASURE_REPO=<scratch clone> cargo test --release --lib measure_reader_timings -- --ignored` (see *Built-in `librarian` scans*) |
| Can a background-job result wake Codex or Copilot after idle? | [Dated live-host and synthetic-provider measurements](research/2026-10-29-background-wake-codex-copilot.md), with historical source snapshots and their limits |

A gate change has its own order of work: `docs/conventions/changing-an-enforcement-gate.md`.

## What counts as a probe

A probe **reports on the system's state or history** and is expected to be re-run and
compared over time. That is the whole test, and it is deliberately narrow:

- ✅ measures something and prints/returns a result (`friction-probe.py`, `doctor`)
- ✅ scores or ranks against a corpus (`run-tc-benchmark.py`, `legibility_scan`)
- ❌ **builds, installs, fetches, or captures** — `build-windows.sh`, `install-lsp.sh`,
  `install-ollama.sh`, `fetch-models.sh`, `retrieval-stack.sh`, `capture-screenshot.sh`,
  `capture-dashboard.js` are infrastructure, not instruments. They are in `scripts/` and
  are deliberately **not** listed below.

---

## Before you trust any probe on this page

Each rule below was earned by a measured failure in this repo. They cost more to skip
than to follow. **Deliberately not numbered in the lead sentence** — the line here read
"Four rules" while six stood beneath it, which is the same defect the page is about: a
count of a section's own contents is a premise every addition falsifies, and nobody
re-reads the lead when appending.

1. **Calibrate against a known-good instrument on the overlap before extending one.**
   `friction-probe.py` was checked against TU-7's published immediate-repeat figures first
   — ratios 0.9 / 0.82 / 0.63 with the ordering preserved — and only then trusted for the
   families TU-7 never measured. A ratio near 1 licenses the extension; a large one
   localises a defect in the *new* instrument.
2. **Name what the predicate literally counts, then compare that to your question.**
   `cc.py` summed `message.usage` per JSONL line for months, inflating every cost figure
   **2.1–2.6×**, because one completion is written as 2–3 lines each carrying an identical
   usage dict (fixed 2026-08-20, `llm-proxy:38d80eb`). It returned a plausible number and
   no error, which is why nothing raised.
3. **A truncated read is a floor, never a count**, and **a zero is evidence about the
   search, not about the world.** Check whether your filter selects *against* the
   population you are characterising — it has, here, more than once.

4. **The predicate you supplied from memory is the one that fails silently — run a
   positive control.** Rules 1–3 are about reading output someone else produced. This one
   is about the instrument you just wrote: a path, a pattern, a sort key, a field name.
   Three in one session, 2026-08-21 — a version-keyed plugin cache probed at a flat path
   (empty output, **not** `0`, and nearly reported as one); a backtick eaten by
   `grep -c "$s"`, returning `0` for a string present exactly once; and `sort` over
   `ps lstart`, which orders by **weekday name** and ranked two-day-old processes as the
   newest on a machine whose newest was 17 seconds old. **The third returned no zero at
   all** — a complete, well-formatted, entirely wrong answer — which is why rule 3 does
   not reach it. Before believing a result, make the instrument find or rank one case
   whose answer you already know. (`reconnaissance-patterns:R-104`, widened.)

5. **When two measurements of one thing disagree, reconcile by RE-RUNNING, never by
   explaining.** Rules 1–4 govern a single instrument's output. This one governs the
   case none of them reaches: two numbers, both plausible, differing. Measured
   2026-08-30 — two sessions counted the tests in `codescout-embed` that no gate
   command runs and got **33** and **37**. The larger holder wrote "the tree gained
   tests between us", which is cheap, plausible, and was **never checked**. A re-run
   showed the tree had not changed: the gap was four `#[ignore]`d `ollama_*` tests
   padding the total, so 37 is *compiled-but-unreached* and 33 is *live guards
   lost* — two right answers to two different questions, and the explanation would
   have buried both. **A discrepancy closed by a story nobody ran is worse than an
   open one**, because the open one still has someone looking at it.

   Make it structural rather than a virtue. The re-run that caught this happened
   because the other party wanted to know if *they* had missed tests — self-interest,
   not rigour — so a rule resting on either party's diligence is not the reliable
   version. The reliable version is: disagreement triggers a command, not a sentence.

   Two tells from the same day, both cheap and both nearly scanned past. **`exit_code`
   survives `2>/dev/null`** — a misplaced `--list` (before `--`, where cargo rejects
   it) printed `0`, `0`, `0` with `exit_code 1`, and the three zeros read exactly like
   a measurement. And **a count including non-executing members is not a coverage
   number**: `#[ignore]` had concealed a test that could not fail *that same morning*,
   then inflated a number measuring what is guarded *that afternoon* — same attribute,
   opposite direction, eight hours apart, walked into by the person who had just fixed
   the first one.

6. **Most confident wrong answers are a real measurement of an ADJACENT proposition —
   and which check reaches it depends on which kind.** Not a broken instrument: the
   probe ran, reported faithfully, and answered a question next to the one asked. That
   is why re-running it does not help and why the result survives scrutiny. Three
   kinds, three different checks, and **a check for one kind does nothing for
   another**:

   | kind | the probe is right about… | the check that reaches it |
   |---|---|---|
   | **propositional** | a different question | a **positive control** |
   | **temporal** | an instant that has passed | **bracket** the measurement |
   | **sampling** | this observer, read as all | a **second observer** |

   The temporal row is the one that survives careful instrument discipline, so flag it
   hardest: a positive control does nothing there. `cargo fmt --check` reporting a
   mutation that had already been reverted was not a broken probe — it read the file
   perfectly, at a moment that had passed. `stat` either side of a long command, so
   *"the gate passed"* becomes *"the gate passed on THESE bytes"*.

   **Worked instances, and the counterexample, live in
   `reconnaissance-patterns:R-136` — not here.** This row is the index; that entry is
   the source of truth. Duplicating its examples would let the two drift, which is the
   failure this page exists to prevent. Deliberately the only rule above without its
   incident inline; do not "fix" that by pasting them in.

7. **A date-bounded query can carry the clock into its own SELECTOR, and rule 6's
   temporal remedy is a no-op against it.** Rule 6 covers a probe that measured an
   instant which has passed, where bracketing works. This is the other direction: the
   time you run the command silently defines *what the command asks*. Git's approxidate
   completes fields you omit from `time(NULL)`, so `--since='2026-09-01'` does not mean
   the start of that day — it means that day **at the hour you happen to run it**.
   Measured 2026-09-06 at 20:45:38 local: `git rev-list --count --since='2026-09-01'`
   returned **636** where `--since='2026-09-01 00:00:00'` returned **859**. 223 commits,
   26% of the population, exit 0, no warning.

   **Bracketing does not reach this, and neither does a positive control**, because the
   command is perfectly deterministic *within an hour* — re-run it back-to-back and it
   reproduces exactly, which reads as a stable instrument. Only running it at a
   different time of day reveals anything, and that is the one variation nobody makes on
   purpose. The tell that actually surfaced it was an **impossible ordering**: a later
   cutoff returning more rows than an earlier one (`--since='2026-09-01'` → 636 against
   `--since='2026-09-01 02:01:38'` → 807). Fully specify every date —
   `'YYYY-MM-DD 00:00:00'` or ISO with an offset — and when publishing a date-bounded
   count, state the spelling *and* the instant you ran it. A bare-date count is not
   reproducible by a reader an hour later, and nothing in its output says so. Live
   in-tree instances: **zero**, swept at `c9e6cb6b` (see the bug file) — the exposure is
   ad-hoc measurement, which is exactly how it was found and one step from a published
   wrong denominator.
   (`docs/issues/archive/2026-09-06-a-bare-date-in-gits-since-is-filled-from-the-current-wall-clock.md`)

**There is deliberately no separate long form.** Each rule above carries its own
incident inline, and cites the artifact holding the detail. Do not replace this with a
pointer to a fuller list elsewhere — the line that stood here until 2026-08-30 promised
"the long form, with the incident list, is the **Measurement** iron rule in
`CLAUDE.md`", and no such rule exists in either `CLAUDE.md` on this machine: the
project one has no *Measurement* section and no *Iron Rule* heading, and the global one
has an `## Iron Rules` section with no *Measurement* rule and no incident list in it.

That partial match is what made it dangerous rather than merely wrong. A reader
chasing the pointer lands on a real `Iron Rules` section, finds no *Measurement* rule,
and concludes they mis-remembered — which is a quieter failure than landing nowhere.
It is also invisible to `audit_doc_refs`, which checks paths, symbols, line refs and
links; a prose reference to a **named section in another file** is none of those. And
it sat in the one page whose header says *start here before answering a question with
a number*, promising the most load-bearing thing it could — so a reader who did not
follow it saw nothing wrong. Found by `codescout-ae`, who ran the grep twice (literal
word, then heading forms) before calling it dangling, on rule 3's own terms.

---

## Standalone scripts

Every standalone probe is an entry of a `probes` collection, and the title of the entry is the question it answers. Most are in `quality/probes`; `runtime/probes` and `knowledge/probes` hold the rest. `codescout box quality/probes list` lists a collection (`--all` adds the retired entries), and `codescout box find "<words>" --tag probe` searches the probes of every box. An entry holds what the probe measures, how to run it and what it does not check, and the script too when the script moved. A script that CI, a hook or another script runs or loads by path stays in `scripts/` or `bundled/`, and its entry names that path and says why.

---

## Built-in `librarian` scans

Read-only by default. These are the probes you already have without leaving the tool.

| Action | Measures | Note |
|---|---|---|
| `librarian(action="doctor")` | Catalog drift: `abs_path` form, ADS colons, `..` segments, missing-on-disk files, worktree-scoped rows, frontmatter-id vs catalog-id mismatch. Also bug-record and statement-validity checks, including the `claim_liveness` family — `claim_held_by_live_session` (informational — carries the paste-ready `uds:` address), `claim_held_by_dead_session`, `claim_unresolvable_here`, `claim_without_claimant` — for a `status: taken` bug whose claiming session is live, dead, unresolvable here, or unnamed. Also augmentation checks — `augmentation_declared_but_absent`, `sidecar_shape_drift`, `params_behind_body`, `params_status_drift` — for a declared augmentation whose sidecar/params has drifted from what the file body actually holds | Read-only unless you pass `fix=…`. Opt-in repairs are individually gated and dry-run by default. **`claim_liveness` is machine-local**: `claim_unresolvable_here` fires for a claim made on another host and is **not** evidence the claim is dead. **This row lists a subset**, and deliberately no longer says how large the whole is: the count that stood here went stale the next time a check was added, which is the stored-count failure this file warns about elsewhere. Derive it — `Check::ALL` in `src/librarian/tools/doctor.rs` is macro-generated from the same arms as the variants, so it cannot drift from the set that actually runs. **`open_bug_cited_from_source` is the one whose zero needs reading carefully**: it reports a live bug file cited by path from a **source** file whose citation has been unmodified and uncommitted-against for 7 days — the tell that its fix already shipped while the record stayed open (measured 2026-09-06: four live `high` records, gaps of 3 days, 4 days and same-day, all invisible to `non_terminal_status_with_fix_anchor` because that one needs the bug FILE to declare an anchor and none of them did). Its zero is scoped three ways and `catalog_health.open_bug_source_citations` states all three: markdown citations are excluded by design, a citation **wrapped across two lines** is invisible because whitespace terminates the path token (one such citation existed in this repo), and anything inside the 7-day settling window is counted in `suppressed_as_unsettled` rather than reported **by this check** — since 2026-09-16 that same set is reported by `open_bug_under_live_edit` below, so the counter is a suppression record for *this* row rather than a statement that nothing was said about those files. It is a **worklist, not a verdict** — a doc comment may cite a bug as rationale rather than as a fix, and nothing in the path distinguishes the two. **`open_bug_under_live_edit` is its working-tree complement, and the PAIR is the point rather than the second check.** The set discarded above as false-positive class 1 is the entire answer to a different question — *is a session working this bug right now?* Same walk, same `status_file` calls, opposite reading, **no new data source**: the first design shelled out to `bundled/file-provenance.py` and was rejected on reading it, because that parses Claude Code transcripts across every `~/.claude*` profile — a substrate codescout does not own, with a documented Bash blind spot. It fires on an `open` or `investigating` record (never `taken`; those declare a claimant and the `claim_*` family owns them) cited from a source file with **uncommitted** changes, and is **informational** on the bar `Check::is_informational` states: the remedy is not an edit the reader can make, since the claim belongs to whoever holds the edit — the row says ASK and names `file-provenance.py` as the resolver. **Why it exists:** 2026-09-16, a session reached an `open`, unclaimed bug whose filer had already written its regression test — uncommitted, in the file the fix needed — and the only thing that surfaced it was running provenance by hand. Every `claim_*` check keys on a row **already marked `taken`**, so the family is complete over the population that has declared itself and structurally blind to the one that has not, which is exactly the party you collide with. **It matches by SLUG where the settled check matches by exact path, and that asymmetry is load-bearing rather than sloppy:** a fixer writes the path the record is *going* to have — the measured case cited `docs/issues/archive/<slug>.md` while the bug still sat at `docs/issues/<slug>.md`, so the extractor found the token and the **lookup** discarded it. Widening the settled check the same way is a different decision and was deliberately not taken. **Its zero needs a control and one was run** — against this repo it returns **0**, and a planted dirty `.sh` citing a live bug returns **1**, naming that bug and that file, so the zero is a real zero and not a dead check; re-derive it that way rather than citing this. It inherits every bound of the settled check above and adds two of its own: it sees only sessions that have **cited the bug from source**, so a session working a bug without naming its path is invisible, and `.md`-only work is invisible for the same reason markdown is excluded above. Its zero is never evidence that nobody is working anything |
| `librarian(action="audit_doc_refs")` | Stale code references in markdown — paths, symbols, line refs, link targets — against the filesystem + LSP index | Manual; run before a doc-heavy merge. **Many findings are false positives** by design: any backticked token that looks like a path is checked, so `message.id`, `usage.db` and `/tmp/...` all register. Read the severities, not the count |
| `cargo test --test doc_tool_refs` | Whether a **present-tense** surface names a tool or a parameter that does not exist. Since 2026-09-20 that population includes `docs/augmentations/*.yaml` — the `prompt:` field only — which no other instrument on this page reaches | **The YAML half exists because an augmentation `prompt:` is executable prose, not documentation.** It is delivered into a model's context verbatim: `doc(action="gather")` returns it under a top-level prompt key, and `librarian(action="context")` renders it as a standing instruction. Confirmed at runtime 2026-09-20, both paths, on artifact `f2ecdd76a6189efb` — that was the one unverified premise of `docs/issues/archive/2026-09-02-augmentation-prompts-prescribe-dead-tools-and-no-gate-reads-yaml.md`, whose § Fix asks for exactly this and whose § References notes this directory appeared in no row here. Four bounds, each of which would otherwise make you mis-read a green run. **(1) The YAML half is gated on the `librarian` cargo feature** — it reads the sidecar through the production reader — so `cargo test --no-default-features` compiles the markdown guards and *silently omits* this one; read the default lane. **(2) An address reads `<file>#prompt:<line>`, and that line is the line of the YAML SCALAR, not of the file** — neither the parser nor the sidecar struct carries spans, and a flow-scalar prompt is one line by construction. The finding quotes the offending text; grep that. **(3) A zero-argument call is not billed**, inherited from the markdown grain — which is what keeps a Rust function quoted in a prompt from reading as a dead tool, and is a real blind spot in the other direction. **(4) The corpus is CLEAN as of 2026-09-20** — 24 sidecars, 146 citations, 0 findings — so the real scan cannot produce the RED that proves it works. Wiring is established by a seeded fixture read through the same reader and by six mutations on the scan itself, all KILLED; do not read the green as evidence on its own. The escape, owed under `IC-6`, is a marker on the offending line — `<!-- doc-tool-refs:ignore` plus the backticked tool name — deliberately NOT the `audit-doc-refs:ignore` token, so a stale-path suppression cannot silently cover a dead-tool call |
| `index(action="verify")` | Semantic-index integrity: coverage against the indexer's **own** walk (`expected_files` vs `stored_files`, `missing_*`, `orphan_*`), `empty_eligible_dirs` (an eligible top-level dir with files on disk and none indexed), `chunks_without_vectors`, and `git_sync` — reduced to one `verdict`: `complete` / `stale` / `incomplete` | Read-only; never prunes, because a bad walk reporting everything as an orphan would otherwise delete a live index. **Use this instead of `sqlite3` on `.codescout/embeddings/*.db`** — that file may belong to a backend that is not in use (`CODESCOUT_VECTOR_BACKEND` unset defaults to Qdrant under `server-stack`), and it answers plausibly anyway: `bug-fix-session-log:F-66`. **`chunks_without_vectors` is a measurement only under sqlite-vec**; Qdrant returns 0 structurally, since a point carries payload and vector together. `missing_*` is EXPECTED to be non-zero whenever `git_sync` is behind — that is what the `stale` verdict means, and reading it as breakage is the false alarm the arm ordering exists to prevent. Samples cap at 20; counts are exact |
| `librarian(action="legibility_scan")` | Refactor candidates, ranked by *observed* cost — joins `usage.db` friction to the AST symbol index | Consumes `friction_target`, which is NULL on ~96.6% of rows and only ever populated on friction rows (errors/overflows), so its input is sparse by construction |
| `librarian(action="link_scan")` | Citation graph health: dangling and ambiguous `PREFIX-N` tokens, `cites` edges | `write=false` reports, `write=true` materialises. Idempotent |
| `cargo test a_p50_session_stays_under_the_committed_emission_byte_ceiling` | Total bytes after the primary block a median session receives — every emitted `Content` block, not only guide-marked ones | Renamed + widened 2026-09-02 (Plan 3 Task 2) from `..._guide_byte_ceiling`, which counted only blocks carrying the guide marker. Simulates 6 shapes against a live server; still does NOT model multi-topic sessions or the session opener (its ledger key is stamped before every call, so it always declines). **12,116 B is a FLOOR of what the name claims, not a total**: `session-opener` and `guide-sections` share one corpus, and on a real, unwarmed first call the opener DISPLACES that call's section bytes rather than adding to them. A conservation model — not a measurement taken here — puts a real p50 session at ≈15,351 B, roughly 2,051 B above the current `CEILING = 12,244` B. See `docs/superpowers/specs/2026-09-02-retrieval-engine-coordination-design.md` § *Problem 4* for the row-by-row table and the derivation. Re-measured 2026-11-20 (E4c-1 Task 6, after edits to the `id` and `rel_path` rows of § Artifact Model): total 12,237 B, margin 7 B (the failure message at `CEILING = 0`; the same commit before the edit: 12,228 B, margin 16 B, inferred by subtracting the edit's byte delta from two such readings, which agree) |
| `CODESCOUT_MEASURE_REPO=<scratch clone> TMPDIR=/dev/shm scripts/with-slot.sh cargo test --release --lib measure_reader_timings -- --ignored --nocapture` | The E4b2-R14 time targets of the derived-index readers, through their real entry points on a current index: `event_list`, `graph` at depth 3, `state_at` by commit and by timestamp, `workspace_state_at` at project scope and over an umbrella of three clones, `find` at scope `repo` and `umbrella`; each prints its first call and min/median/max of 7 beside its target. **The time targets are soft** (operator ruling, 2026-11-19): a case over its target prints `SOFT MISS: <case> <median> ms (target <t> ms)` and the run ends with `soft misses: N of M`; a miss does not fail the test, a wrong answer (shape, counts, the derived path taken, the cold-round checks) does. Then the number of cold clones (no index yet) that one `find` at scope `umbrella` answers within the fan-out budget (rounds double from 4, then bisect) | Ignored test in `src/librarian/derived/reader.rs`, beside `measure_refresh_timings` (the refresh paths, E4b1-R12). It commits a fixture into the clone (and merges a side branch into it) and clones beside it, each cold clone with a commit that names it: give it a fresh scratch clone, remove `<clone>-*` after. **Blind spots:** a warm page cache on `/dev/shm` (no disk latency); no concurrent load of its own (other work on the machine still shares the CPU); and this repository's shape (on 2026-11-19: 3,081 documents with the fixture, 212 resolved citations, 228 entry documents of which the fixture adds 200; 8,278 first-parent commits), so another repository's numbers are not these. **Every id the test passes is a 16-hex id and its old catalog is empty**, so each call takes the full-scan branch of `read_by_hex` (`doc_ref.rs`: the old id of every document of the index computed and compared); in production a hex id with an old-catalog row takes one stored-row lookup, so these times overstate that step. **The timings are the tool's own call** (`Artifact::call`, `workspace_state_at::call`): the MCP adapter and the `OutputGuard` serialization are not in them. **Where the cutoff sits on the history decides `state_at` by commit**: the test also reads a first-parent commit near the root and the commit of a merged side branch (which no first-parent walk meets, so the position walk goes to the root). On 2026-11-19, three runs of 7 (median of the medians / worst single call): by commit near the root 283 / 299 ms and at the side branch's commit 223 / 231 ms, both over the 150 ms target: the known soft misses, to be optimised later (a first-parent index, E5); by timestamp near the root 224 / 231 ms (target 400); `workspace_state_at` at project scope by commit near the root 293 / 301 ms and at the side branch's commit 1.39 / 1.43 s (target 2.5 s). A case over its target prints `SOFT MISS`; it does not fail the test. **The cold-clone count is CPU-bound and all-or-nothing near the edge**: 16 to 17 fit on 64 threads (2026-11-19, three runs); with 18 or more at most one answered. A partial round is retried until no member is pending, so rounds do not overlap |
| `librarian(action="audit_log")` | Cross-machine mutation forensics: who mutated which catalog row, when, from which host — merges this host's local `catalog_audit` rows with other hosts' committed shard files (`.codescout/audit/*.jsonl`) for the queried repo. `export=true` writes this host's own new rows to its shard (commit the file to share it); `prune_before_ms`+`confirm` prunes | **Freshness is bounded by each host's last `export=true` call *and* its last commit of that file, not by its actual activity** — a host that changed nothing and a host that changed plenty but never exported or never pushed are indistinguishable in the merged view. See `docs/conventions/cross-machine-catalog-resume.md` § *Why a clone is never enough* for the fuller asymmetry (a fresh clone answers for other hosts' history but has none of its own until it exports) |
| `librarian(action="status")` | Whether a `reindex` is running **in this catalog** and how far along — one row per PID carrying `done` / `total` / `scope`, plus `stale` rows whose writing process is gone and `unparseable` ones this build cannot decode | Read-only and **lock-free by design**: it sits in `is_write`'s unconditional-read arm because a running `reindex` holds the cross-process write lock, so classified as a write it would block until that run ended and then report, truthfully, that nothing was running. **It covers the EMBED LOOP only** — the walk/classify phase that precedes it publishes nothing, so a long walk reads as idle. **An empty `running` is the answer to over-trust**: a reindex on a binary built before `90336870` publishes nothing at all, and this call sees only the catalog it is connected to. The returned `note` states both — read it rather than the empty array. **Compare `done` across two calls; never read elapsed time as health.** A suspended laptop inflates `heartbeat_age_ms` without the run stalling (~1 h of standby inside a healthy run, measured 2026-09-04), and a genuinely slow run is indistinguishable from a dead one by age. Liveness is the holder's PID and is only trustworthy since `01b185d6` — before it, `process_alive` returned `true` for any pid ≥ 2^31 |

## Skill-driven

| Skill | Measures | Note |
|---|---|---|
| `analyze-usage` | Nine canonical SQL queries over `usage.db`: tool popularity, error breakdown, overflow, latency buckets, slow commands, per-session summary, LSP starts and failures | **No error-taxonomy query keyed on `err_family`** — a gap worth knowing when you are asked to "measure frictions"; use `friction-probe.py` for that axis. Queries A and G count MCP calls only: the door's `call:<tool>` rows are reported apart in A as `door_calls`, and they appear as rows of their own in the by-tool query B. A `run_command` row reads `success` when the tool delivered a result, so none of the nine queries sees a failed command: use `friction-probe.py` (`command_failures`) |
| `claude-traces` | Session cost, message timeline, tool sequences (`cc.py`, JSONL) and token/profile/per-call detail (`lf.py`, Langfuse) | `cc.py` **honours `CLAUDE_CONFIG_DIR`** (`:23`) — the earlier caveat here, that it read only `~/.claude`, described a defect that has since been fixed and was still being cited as live on 2026-09-22. Residual limit: **one config dir per invocation**, so on a multi-profile machine enumerate the profiles and invoke per profile; a single run silently covers one of them. Two byte-identical copies exist (codescout and `llm-proxy`); which is canonical is unresolved |

## Cross-repo

| Probe | Measures | Note |
|---|---|---|
| `llm-proxy` · `lf.py mismatches --check` | Requested-vs-served model divergence (silent fallback detection) | Drives a standing systemd `--user` tripwire (`llm-mismatch-watch.timer`); a reroute leaves the oneshot `failed` |
| `llm-proxy:scripts/record_shim.py` | What a Claude Code client actually **sent**: the request's `thinking` object, `stream` flag, `anthropic-beta` header, model and tool count — keyed by session id. Run it on `:8099`, it forwards to the real proxy on `:8082` | The proxy does **not** log any of this (`build_langfuse_input` keeps system/messages/tool_names/tool_count only), so no request-shape question is answerable from past traces — the observation must be made fresh. **An export cannot point a client at it**: Claude Code resolves `ANTHROPIC_BASE_URL` as `CLI --settings > profile settings.json > shell env`, so use `--settings '{"env":{"ANTHROPIC_BASE_URL":"http://localhost:8099"}}'`. Match records to runs by `session_id`, never by prompt text |
| `llm-proxy:scripts/thinking_by_session.py` | How much thinking **text** reached Langfuse per session — blocks, chars, signed count | `0 blocks` (model did not think) and `1 block / 0 chars / signed` (capture failure) are **different results**; do not merge them. `traces=0` right after a run is ingestion **lag** — re-query in ~30 s before concluding absence; both were observed 2026-08-27. Pairs with the shim: separately each is compatible with several causes of `thinking: ""`, together they discriminate |

---

## Open questions on this page

- **TC-suite size disagrees with itself.** `run-tc-benchmark.py`'s docstring says a
  **20-TC** suite; `trackers/retrieval-benchmark.md` is titled a pinned **25-TC** log.
  Recorded rather than resolved — whoever next runs the benchmark should settle which is
  current and correct the loser.

## Adding a probe

1. Write the script with a `--help` and a module docstring that states **what each predicate
   literally counts**, not just what it reports. It takes the repository root from
   `CODESCOUT_PROJECT` (`codescout py` sets it), else from the git toplevel, and never from the
   path of its own file: attached to an entry it sits six levels below the root, and a root taken
   from `parents[1]` points at another directory without an error. It guards `main()` with
   `if __name__ == "__main__":`, so a test can import it. `tests/test_probe_roots.py` checks the
   root of each moved probe.
2. Document its blind spots *in the code*, next to the predicate. `friction-probe.py` is
   the worked example: every metric's docstring says what it cannot see, and the compare
   mode refuses to hand over a delta that its own power check does not support.
3. File the entry; the entry is the record, and no row is added here. Its title is the question
   the probe answers. `codescout box probes add '{"title":"…","kind":"probe","fields":{"topics":["…"]}}' --attach <script> --text body -`
   files it in `runtime/probes`, the default; the same with `quality/probes` or `knowledge/probes`
   files it in the box of its domain. The body has **Measures**, **Run** and **Know before you run it**.
   A caveat that would make a reader mis-trust a number (a pinned corpus, a hardcoded path, a
   heuristic window) belongs in the last, not in a footnote nobody reaches. Tag the entry in a second
   call, because `add` has no `tags` key:
   `codescout call doc '{"action":"update","id":"<key>","patch":{"tags":["probe"]}}'`.
4. A script that CI, a hook or another script runs or loads by path stays in `scripts/` or
   `bundled/`. File its entry without `--attach`, and say in **Run** why it stays.
5. If it produces a durable series, point it at a tracker under `docs/trackers/` so the
   numbers accumulate somewhere queryable instead of scrolling past in a terminal.
6. If it lives in a sibling repo, add it to **Cross-repo** above *and* give that repo a
   tracker holding the usage and the traps — a probe reachable only by remembering it
   exists is not indexed. The worked example is
   `llm-proxy:docs/trackers/observability-instruments.md`, which the codescout umbrella
   reaches via `doc(action="find", scope="umbrella", …)`.
