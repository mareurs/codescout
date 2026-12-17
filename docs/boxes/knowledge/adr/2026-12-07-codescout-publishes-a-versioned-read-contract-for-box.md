---
kind: entry
status: accepted
title: codescout publishes a versioned read contract for box decisions and timeline; the external consumer tests it against the live binary
anchors:
- src/cli/boxes/timeline.rs#READ_SCHEMA_VERSION sha256:c7c0f3b50706ea2eb8e3b735ab7b5e001a2f4d92e0d39890151ba53f3d9a782e
created: 2026-12-07
entry_kind: decision
log:
- '2026-12-07 accepted created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 accepted confirmed codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-07
---

**Decision:** `codescout box decisions --json` (and `--at`) and `codescout box timeline --json` are a versioned read contract. Each prints `schema_version` (`READ_SCHEMA_VERSION`, now 1), and a test pins every key set. `decisions --json` also carries each decision's lifecycle edges, `rests_on` and `supersedes`, so an outside reader never parses entry bodies. A breaking change raises `READ_SCHEMA_VERSION`; an added key keeps it.

**Scope:** The JSON read output of `box decisions` and `box timeline`, and what the external consumer may rely on from it. It does not cover the Box v2 data model, other verbs' JSON, or what the consumer's gate does with an unknown tool name (an operator ruling on the external consumer side).

**Context:** The external consumer is the first reader of box output outside the crate. Until 2026-12-05 its History test read captured fixtures (`tests/history-source.test.ts`), which cannot fail when the real output drifts, and `consumer/src/sources/history.ts` parsed the `**Rests on:**` line of each entry file. `~/.cargo/bin/codescout` links to `target/release/codescout`, so a release build replaces the binary without the consumer's tests running.

**Alternatives considered:**
- No contract; outside readers parse what they find. Lost: drift is silent until the external consumer shows wrong rows.
- A new verb for lifecycle edges. Lost: it adds a second way to read decisions; extending the existing `--json` costs no new surface.
- A `cs-box` crate as the boundary. Lost: no consumer outside codescout links to it ([[2026-12-08-the-box-boundary-is-the-versioned-json-contract-not-a-crate]]).

**Consequences:**
- now easier: a change in box JSON turns a test red in both repositories before an operator sees a wrong row.
- now harder: every new read surface must extend the pinned key sets, and raising `READ_SCHEMA_VERSION` shows an error row in the consumer's History view until the consumer's `SCHEMA_VERSION` follows (`consumer:c33fa6b`).

**Change scenario absorbed:** codescout changes the `--json` shape of `decisions` or `timeline`; the pinned-key test here and `consumer/tests/codescout-contract.test.ts` against the live binary fail before release reaches the external consumer.

**Revisit when:** a second outside reader appears, or the external consumer stops reading codescout through the CLI.

**Built:** codescout `37ce43b24` (`schema_version`, pinned keys), `82b06e525` (`rests_on`, `supersedes`); external consumer `4393fd1`, `6ec84e2`, `8802ce1`, `c33fa6b`; `consumer/src/sources/history.ts` reads `rests_on` from the JSON (checked 2026-12-07). The pinning tests are `the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys` and `decisions_json_carries_rests_on_and_supersedes_for_decisions_and_empty_for_laws` in `src/cli/boxes/timeline.rs`.

**Contract for the consumer's rulings (reported 2026-12-06, read against source):** after the derived-index opt-in, `box new` writes the readmes and commits nothing (`src/cli/boxes/new.rs`); until that commit `add` writes the entry file without committing it, and after it `add` commits only its own entry from a private index (`src/cli/boxes/commit.rs`); `box decisions --json` reads the working tree, so it lists an uncommitted entry. A change to any of these is a contract change for the external consumer.

**Confidence:** high.

**Promoted from:** [[2026-12-05-codescout-publishes-a-versioned-read-contract-for-box]]
