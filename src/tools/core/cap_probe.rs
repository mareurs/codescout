//! The declarative probe-row table for `IC-13`
//! (`docs/trackers/issue-clusters/IC-13-capped-result-presented-as-complete.md`).
//!
//! `tests/result_caps.rs` scans this file as TEXT — via `probe_row_ids` — to
//! cross-check the `id` field of every [`ProbeRow`] against the `RESULT_CAP`
//! ids declared in `src/`, in both directions. A text scan, not a compiled
//! import, so a gate that reads this module does not depend on how any `src/` item is cfg-gated.
//!
//! Every row's `id` matches exactly one `cap-class: RESULT_CAP <id>`
//! annotation in tracked `src/`. A row records what evidence exists for
//! that cap TODAY, not what evidence a probe test could in principle
//! provide — `Coverage::Untested` names why no behavioural test yet drives
//! the cap past its bound, and `Coverage::NoMarker` names the defect that makes
//! one unwritable (the cap discloses nothing); either reason must be specific enough to act
//! on: "the constant's use site was read until the reason could be stated
//! truthfully" is the bar, not "not got to it yet".

/// Where a marker must be reachable, in the shape the CALLER reads.
///
/// Both variants are needed non-hypothetically: `Grep` declares
/// `OutputForm::Text`, so its primary content block is not JSON on the
/// inline path, and a `JsonPath`-only design could not name a marker for it
/// at all. (Not "never JSON" — the BUFFERED arm emits a JSON envelope for
/// every `OutputForm`, which is what `classify_content_result` relies on.
/// The argument for this variant needs only the inline case.)
#[derive(Debug, Clone, Copy)]
pub(crate) enum Marker {
    /// A path into the primary content block parsed as JSON, e.g.
    /// `"$.counts.truncated"`.
    JsonPath(&'static str),
    /// A substring that must appear in the primary block rendered as TEXT.
    /// Valid evidence even for a JSON-shaped tool response — the check runs
    /// against the block's rendered text, not only for tools whose
    /// `OutputForm` is `Text`.
    TextContains(&'static str),
}

/// Has a mutation actually been run against this cap's marker-emission code?
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mutation {
    /// The production marker emission was deleted, the row observed red,
    /// the deletion reverted.
    Killed,
    /// Not yet mutated. The string says why, and is not optional.
    NotYet(&'static str),
}

/// What's known about this cap's own probe coverage.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Coverage {
    /// A behavioural test drives this cap past its bound and asserts the
    /// marker arrives, through the tool's real call surface or a shared
    /// primitive whose output composes unmodified into that surface's
    /// response. Bounded: the marker check is a byte-level scan of the cited
    /// test's assertions, not a Rust tokenizer, so a cited assertion whose
    /// condition carries an unbalanced `(` in non-code text (a string
    /// literal, raw string, char literal, or trailing comment) can be
    /// certified on message text instead — see `condition_args`' doc
    /// comment in `tests/result_caps.rs` for the measured vector and what a
    /// new row's `cited_test` must therefore avoid.
    Probed {
        marker: Marker,
        mutation: Mutation,
        /// The name of the EXISTING test that drives this cap past its bound and
        /// asserts the marker. Checked by `probed_rows_cite_a_real_test` — this is
        /// a reference, not a note.
        cited_test: &'static str,
    },
    /// No behavioural test YET, **and a marker exists to test for**: the cap discloses
    /// its bite somewhere the caller reads, and nothing yet drives it past its bound
    /// and asserts that. A worklist item — the remedy is a test. The string says WHY
    /// none exists — and "not got to it" is not a why.
    ///
    /// Not for a cap that truncates or suppresses and discloses nothing: that has no
    /// marker to assert, so no test can be written for it, and listing it here as a
    /// coverage gap hides a production defect behind a backlog item. Use
    /// [`Coverage::NoMarker`].
    Untested(&'static str),
    /// The cap truncates or suppresses and **no marker exists** — a caller cannot tell
    /// a bitten result from a complete one. This is `IC-13` membership, a production
    /// defect, not a coverage gap: no test can be written until the cap discloses
    /// itself, so the remedy is a code change, and a worklist of "write a test" would
    /// send a reader at an unwritable one.
    ///
    /// `bug` is the repo-relative path of the `docs/issues/` file (or its `archive/`
    /// twin) that tracks the defect — checked to exist by `probe_rows_are_well_formed`,
    /// so a row cannot be classified here without the escalation having happened.
    /// Several rows may cite one bug when they share a remedy.
    ///
    /// A floor counts only when what it suppresses is ROWS OF THE RESULT: a threshold
    /// that merely gates an advisory beside a whole result withholds nothing from it
    /// (`NOT_A_CAP`, as `LINE_SOFT_CAP`'s annotation says of itself).
    NoMarker {
        reason: &'static str,
        bug: &'static str,
    },
}

/// One `RESULT_CAP` id and what's known about its probe coverage.
pub(crate) struct ProbeRow {
    /// Matches a `cap-class: RESULT_CAP <id>` annotation in `src/`.
    pub id: &'static str,
    pub coverage: Coverage,
}

/// Aggregate counts over a set of [`ProbeRow`]s, computed once so the report line
/// and its own regression test can never drift into disagreement with each other.
///
/// `untested` is a worklist (write the test); `no_marker` is a list of production
/// defects (the cap discloses nothing). Reported as two numbers because they need
/// opposite remedies — one "deferred" figure read as a single backlog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tally {
    pub total: usize,
    pub probed: usize,
    pub untested: usize,
    pub no_marker: usize,
    pub mutation_verified: usize,
}

/// Count `rows` into a [`Tally`]. The one and only place this arithmetic is
/// written — `print_mutation_tally` and
/// `tally_distinguishes_killed_from_not_yet_and_deferred` both call this
/// function rather than each keeping their own copy of the `matches!` pair, so
/// a mutation to the counting logic itself has one site to break, not two that
/// can silently diverge.
///
/// `untested` and `no_marker` are each counted from their own variant, never derived
/// as `total - probed`: the subtraction is how the two populations used to read as one
/// number, and it would silently absorb any variant added later.
pub(crate) fn tally(rows: &[ProbeRow]) -> Tally {
    let count = |pred: fn(&Coverage) -> bool| rows.iter().filter(|r| pred(&r.coverage)).count();
    Tally {
        total: rows.len(),
        probed: count(|c| matches!(c, Coverage::Probed { .. })),
        untested: count(|c| matches!(c, Coverage::Untested(_))),
        no_marker: count(|c| matches!(c, Coverage::NoMarker { .. })),
        mutation_verified: count(|c| {
            matches!(
                c,
                Coverage::Probed {
                    mutation: Mutation::Killed,
                    ..
                }
            )
        }),
    }
}

// TASK 6 MUTATION SWEEP, 2026-09-03 — how every `Mutation::Killed` below was earned,
// published here rather than only in a report so the next reader can RE-RUN it instead
// of re-deriving it. Two constants used to live at this spot, `NOT_MUTATED_YET` ("Task
// 5a is classification-only scope") and `NOT_MUTATED_CENSUS` ("the mutation run for this
// id is Task 6's scope"); both are gone because no row still says either thing.
//
// The method, and it is the OPPOSITE direction from Task 5c's spot-checks — 5c deleted
// the cited TEST's assertion and asked whether the GATE reds, proving the citation is
// wired; this deletes the PRODUCTION marker emission and asks whether the CITED TEST
// reds, proving the test catches the marker disappearing. A row can pass the first and
// fail the second. The truncation itself is never touched: the mutated tree returns a
// result that is still capped and no longer says so, which is `IC-13` exactly. One
// mutation in the tree at a time (`target/` is shared; two live mutations can compile a
// tree that never existed), `git status --short` confirmed empty between rows.
//
// row id                                  | production line suppressed        | cited test red at
// ----------------------------------------|-----------------------------------|------------------
// tool_output.inline_tokens               | output_buffer.rs:466 "@tool_"     | core/tests.rs:1097
// run_command.inline_bytes                | run_command/output.rs:268         | run_command/tests.rs:2118
// tool_output.inline_byte_budget          | read_file.rs:350 (hint)           | read_file.rs:2060
// tool_output.compact_summary_hard_bytes  | core/types.rs:531 "(truncated)"   | core/tests.rs:1180
// doctor.caveat_chars                     | doctor.rs:4445 "…"                | doctor.rs:6636
// audit_doc_refs.files                    | audit_doc_refs/mod.rs:930 "cap"   | audit_doc_refs/mod.rs:1960
// context.max_tokens                      | context.rs:521 "packing"          | context.rs:2327
// context.attestation_exposure            | context.rs:570 verification_state | context.rs:1685
// artifact.get_lines                      | get.rs:749 "shown_lines"          | get.rs:977
// link_scan.findings                      | link_scan/mod.rs:960 "dangling"   | link_scan/mod.rs:1844
// prompts.client_instructions_chars       | prompts/mod.rs:422 trim_note      | prompts/mod.rs:1284
// grep.match_bytes                        | grep.rs:825 "truncated:"          | grep.rs:2031
// preview.default_headings                | headings.rs:93 headings_truncated | preview/default.rs:87
// preview.observation_text                | preview/memory.rs:50 "…"          | preview/memory.rs:148
// tracker_design.existing_trackers        | tracker_design.rs:665-669 hint    | tracker_design.rs:975
// index_state.skipped_sample              | NOT KILLED — see that row         | (n/a)
// command_summary.buffer_query_lines      | run_command/output.rs:269         | run_command/tests.rs:2262
// run_command.stderr_lines                | run_command/output.rs:272         | run_command/tests.rs:2224
//
// Line numbers are as of `9b40742d`. The two rows the Task 5c census does not cover
// (`audit_doc_refs.files`, `context.max_tokens`) had their emission sites located for
// this sweep: `enforce_file_cap`'s refusal message and `pack_entry_anchor`'s `packing`
// key, both cited above. Note `prompts/mod.rs`: the census recorded the `trim_note`
// writer at `:414` and `SHORT_NOTE` at `:377`; at this HEAD they are `:422` and `:385`,
// an 8-line drift, so the census's line numbers were re-verified rather than trusted.
//
// Of the 18 rows in the table above — the 2026-09-03 sweep's own population, scoped that
// way on purpose so a later append cannot falsify the ratio — 17 were killed. The one that
// did not is `index_state.skipped_sample`, and its row carries the finding: its declared
// marker names the capped payload rather than a disclosure beside it, so no mutation of the
// line the census names can suppress a marker while leaving the cap standing.
//
// ---- APPENDED 2026-09-10 (`doctor` per-project isolation merge) ----
//
// Same method, one new cap, run separately from the sweep above rather than folded into
// it. Run against the MERGED WORKTREE, not a clean checkout — stated plainly rather than
// implying the protocol's "`git status --short` empty between rows" precondition held,
// because it did not: the merge resolution was uncommitted at the time. What that
// precondition protects against is TWO live mutations compiling a tree that never existed,
// and there was exactly one. The mutated line and the observed red are recorded so the next
// reader can re-run this against a clean tree and disagree if it fails to reproduce.
//
// doctor.outside_roots_display             | doctor.rs:1356-1359 elision count | doctor.rs:10794
//   observed `left: Null / right: Number(4)`, message "14 roots seeded, 10 shown, 4 elided".
//   The truncation itself was left standing — the mutated tree still `take(10)`s and simply
//   stops saying that it did, which is `IC-13` exactly.
//
// ---- AMENDED 2026-10-16 (floor/ceiling classification) ----
//
// `context.attestation_exposure` is struck from the sweep table above and from `PROBE_ROWS`:
// it is not a `RESULT_CAP`. Its floor gates the `verification` advisory block beside a
// neighbourhood that is returned whole either way, so no row of the result is withheld — the
// shape `LINE_SOFT_CAP` already records as `NOT_A_CAP`. The sweep's census of that row (cited
// test red when `context.rs:570` is suppressed) was correct and is left standing as a fact
// about that test; what changed is the claim that the row belongs in a table of result caps.
// The sweep's own population is therefore 17 rows, of which 16 were killed (the 17th is
// `index_state.skipped_sample`, still NOT KILLED), where it read 17 of 18. The same sweep's
// `doctor.exposure_threshold` — a floor that DOES drop rows of the result — is now
// `Coverage::NoMarker`, with its bug filed.
//
// AMENDED 2026-10-17: both `NoMarker` doctor rows filed on 2026-10-16 are fixed and are
// `Probed` now. `doctor.exposure_threshold` publishes `summary.below_exposure_floor`
// (per-check counts of the candidates the floor withheld, split in-scope / out-of-scope,
// the floor itself, and the scope the counts range over), and
// `doctor.recently_touched_walk` publishes `walk_truncated` (the ceiling bit INSIDE the
// settle window), `walk_ceiling_reached` and `walk_unavailable` in
// `catalog_health.open_bug_source_citations`.
//
// The rule, once: a floor is a `RESULT_CAP` iff what it suppresses is rows of the result.
//
// `read_file.json_path_route_room` was struck by the same rule on 2026-10-16. Its floor only
// chooses the wording of a page's `next` (literal route vs the same continuation in prose);
// the cited test follows either to the last line on every path length (`last == total`), so
// the caller receives the whole value both ways. Its row was `Probed` + `Killed` (mutated
// 2026-10-07: the floor at 0, and at 20,000, each turned the cited test red); that evidence
// still holds for the test and is no longer counted as result-cap coverage.

/// One row per `RESULT_CAP` id declared in tracked `src/` — 66 as of the
/// 2026-09-02 census. The id list is derived from
/// [`every_cap_constant_is_classified`]'s own const-declaration parser over
/// `git ls-files src` (`tests/result_caps.rs`), never copied from a report or
/// from a shell `grep` — a `grep(pattern="cap-class: RESULT_CAP", path="src")`
/// over this very file matches its own prose about itself, which is exactly
/// the self-matching-instrument hazard `tests/result_caps.rs`'s header warns
/// about (`IC-18`). `tests/result_caps.rs`'s correspondence check keeps the
/// two lists from drifting apart in either direction.
pub(crate) const PROBE_ROWS: &[ProbeRow] = &[
    // -- src/map/mod.rs --
    ProbeRow {
        // BOUND: the cited test renders 5 nameable collections against `MAP_NAMES_CAP` 3; the
        // `5 more: ` count beside the 3 names says that others exist. Mutation: not run.
        id: "map.names",
        coverage: Coverage::Probed {
            marker: Marker::TextContains(" more: "),
            mutation: Mutation::NotYet(
                "the count in the named row was not deleted and the row observed red",
            ),
            cited_test: "the_more_row_names_at_most_three_and_counts_every_unrowed_collection",
        },
    },
    ProbeRow {
        // BOUND: the cited test renders a name one character past `MAP_NAMES_BUDGET` 420; the
        // row then keeps the `1 more collections` count with no name. Mutation: not run.
        id: "map.names_budget",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more collections"),
            mutation: Mutation::NotYet(
                "the more-collections emission was not deleted and the row observed red",
            ),
            cited_test: "the_names_budget_is_inclusive",
        },
    },
    ProbeRow {
        // BOUND: the cited test renders 13 memory topics against `MEMORY_CAP` 3; the `10 more
        // topics` row carries the count. Mutation: not run.
        id: "map.memory_rows",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more topics"),
            mutation: Mutation::NotYet(
                "the more-topics emission was not deleted and the row observed red",
            ),
            cited_test: "memory_cap_folds_every_other_topic_into_a_counted_more_topics_row",
        },
    },
    ProbeRow {
        // BOUND: the cited test renders 9 rows against `MAP_MAX_ROWS` 8; the `N more
        // collections` row carries the exact count of the dropped box row. The one row dropped
        // without a count is the optional project row (see `render`). Mutation: not run.
        id: "map.rows",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more collections"),
            mutation: Mutation::NotYet(
                "the more-collections emission was not deleted and the row observed red",
            ),
            cited_test: "an_over_row_cap_map_counts_every_dropped_box_row",
        },
    },
    ProbeRow {
        // BOUND: the cited test makes three box rows of 150-character names, past `MAP_BUDGET`
        // 500; the `N more collections` row carries the exact count. Mutation: not run.
        id: "map.budget",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more collections"),
            mutation: Mutation::NotYet(
                "the more-collections emission was not deleted and the row observed red",
            ),
            cited_test: "an_over_budget_map_counts_every_dropped_box_row",
        },
    },
    // -- src/tools/core/guide_emit.rs --
    ProbeRow {
        id: "guide_emit.auto_inject_bound",
        coverage: Coverage::Untested(
            "behavioural tests drive an oversize guide past the bound and assert a pointer \
             ships and the topic stays unstamped (guide_emit.rs and server.rs guide_hint_tests), \
             but no row has been certified against this table's marker grammar and the bound \
             constant itself has not been mutation-checked",
        ),
    },
    // -- src/tools/core/types.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 13,685 B against the 10,000 B oversized threshold
        // (`MAX_INLINE_TOKENS` 2500 x 4). Marker written by production at
        // `src/tools/output_buffer.rs:466`.
        id: "tool_output.inline_tokens",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("@tool_"),
            mutation: Mutation::Killed,
            cited_test: "call_content_buffers_at_token_threshold",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds ONE 11,000 B line against the room the truncated response leaves for
        // stdout: 9,608 B for `cat @cmd_<8 hex>` (the 10,003 B inline limit, less the 383 B
        // stdout-less response with the clipped-line hint, less the 12 B `\"stdout\"` key),
        // measured from the response by `inline_stdout_room` and no longer a fixed 300 B or 800 B
        // reserve. Marker written by production in `capped_hint`, called from `truncation_hint`.
        id: "run_command.inline_bytes",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.truncated"),
            mutation: Mutation::Killed,
            cited_test: "run_command_buffer_only_large_single_line_does_not_rebuffer",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds a 13,212 B SINGLE line against `INLINE_BYTE_BUDGET` 9,000. Marker
        // written by production at `src/tools/read_file.rs:350`, literal at `:442-443`.
        id: "tool_output.inline_byte_budget",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("json_path"),
            mutation: Mutation::Killed,
            cited_test: "read_file_buffer_single_oversized_line_still_fits_the_threshold",
        },
    },
    ProbeRow {
        // Task 5a's comment (preserved below in spirit) cited a COMPOSED PAIR, not one
        // test: `many_headings_escalates_to_map_shape_even_when_bytes_fit` (tests.rs)
        // drives HEADINGS_HARD_CAP past its bound through ReadMarkdown's real call
        // surface, but asserts only JSON key presence (`headings`, `file_id`) — never the
        // literal "@file_" text. `format_compact_map_shape_renders_indented_headings`
        // (tests.rs) asserts `contains("@file_xyz")`, but calls `format_compact` on a
        // hand-built JSON literal that already carries `file_id: "@file_xyz"` — it never
        // drives HEADINGS_HARD_CAP at all. `Coverage::Probed`'s `cited_test` field names
        // ONE test that both drives the cap and asserts the marker; neither of these does
        // either half completely, and Task 5b searched further (per this file's own
        // header) and found no third candidate: `read_markdown_call_content_returns_text_map_not_json`
        // (tests.rs) drives the cap cleanly (41 headings, ~1.8KB, well under the byte
        // budget) through the real `call_content()` surface, but its assertions check for
        // "lines"/'L', never the literal "@file_" substring;
        // `format_compact_live_renders_a_long_file_as_map_shape` (tests.rs) does assert
        // `contains("lines  @file_")` against a real read, but its generated fixture has 3
        // headings against HEADINGS_HARD_CAP=40 and ~14 KB against the
        // MAX_INLINE_TOKENS*4=10000-byte oversized threshold, so its MAP-shape escalation
        // is driven by the byte-size path, not the headings-count path — confounded
        // evidence for a different cap. Reclassifying to `Untested` rather than inventing
        // a citation for a claim no single test backs.
        id: "markdown.headings_hard_cap",
        coverage: Coverage::Untested(
            "Task 5a's Probed claim (marker TextContains(\"@file_\")) cited a composed \
             pair of tests, neither of which alone drives HEADINGS_HARD_CAP past its \
             bound AND asserts the \"@file_\" marker in the same body; see the comment \
             above for the full breakdown, including two further candidates ruled out on \
             direct measurement",
        ),
    },
    ProbeRow {
        id: "tool_output.compact_summary_bytes",
        coverage: Coverage::Untested(
            "the two candidate fixtures each drive content past both the soft cap and its \
             sibling hard cap in the same call, so no assertion isolates the soft cap \
             specifically from tool_output.compact_summary_hard_bytes",
        ),
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 3,901 B against the 3,000 B hard cap. Marker written by production
        // at `src/tools/core/types.rs:531`.
        id: "tool_output.compact_summary_hard_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("truncated"),
            mutation: Mutation::Killed,
            cited_test: "call_content_caps_compact_summary",
        },
    },
    ProbeRow {
        id: "tool_output.largest_array_depth",
        coverage: Coverage::Untested(
            "the only candidate test (nested_payload_beats_a_shallow_but_smaller_array) \
             nests to depth 3; MAX_DEPTH is 4, so the cap's own threshold is never reached",
        ),
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // seeds ONE 40,008 B field in an envelope that carries its own `output_id`, against
        // `INLINE_BYTE_BUDGET` 9,000 — so it is the BUDGET that binds there, and the cited
        // marker proves a cut announces itself. This const is the per-field FLOOR, which
        // binds only when every field is already at it; that case ends in the `@tool_*`
        // fallback and carries no marker, so it is pinned by
        // `a_prebuffered_envelope_that_cannot_be_clipped_falls_back_to_a_tool_handle`, which
        // a row cannot also cite. Marker written by production in
        // `util::text::elide_middle_bytes`, called from `clip_prebuffered_envelope`.
        id: "tool_output.prebuffered_field_floor",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("bytes shown"),
            mutation: Mutation::Killed,
            cited_test: "a_prebuffered_oversized_envelope_is_clipped_not_rebuffered",
        },
    },
    // -- src/tools/semantic/limit.rs --
    ProbeRow {
        id: "semantic_search.max_limit",
        coverage: Coverage::Untested(
            "MAX_LIMIT lowers a larger limit and `SemanticSearch::call` stamps `limit_note` at \
             three return sites; the resolve_limit unit tests assert the note, but no test \
             drives a populated retrieval stack through `call` past 100 to read the stamp",
        ),
    },
    // -- src/tools/symbol/symbols.rs --
    ProbeRow {
        id: "symbols.find_results",
        coverage: Coverage::Untested(
            "FIND_SYMBOL_MAX_RESULTS has no test seeding more than 50 matching symbols to \
             a name search; existing find-by-name tests use small fixture corpora",
        ),
    },
    ProbeRow {
        // Verified against `Symbols::output_form()` (`src/tools/symbol/symbols.rs:356`,
        // pinned by `symbols_declares_output_form_text`): the primary block is TEXT, so a
        // `JsonPath` marker is unreachable regardless of nesting — and the nesting was
        // also wrong (`by_file_overflow` lives at `$.overflow.by_file_overflow`, not
        // `$.by_file_overflow`; see `OutputGuard::overflow_json`). `format_search_symbols`
        // (`src/tools/symbol/display.rs`) now reads it back and names the count in the
        // rendered text — closing
        // docs/issues/archive/2026-09-03-symbols-by-file-overflow-is-an-unrecorded-ic-13-member.md.
        // Mutation-verified: the marker was observed absent before the fix (RED) and
        // present after (GREEN) against the same fixture.
        id: "symbols.by_file",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("breakdown"),
            mutation: Mutation::Killed,
            cited_test: "symbols_with_overflow_names_the_capped_file_breakdown",
        },
    },
    ProbeRow {
        // The cited test drives a zero budget (the deterministic stand-in for a directory too slow
        // to finish) through `Symbols::call` and asserts the rendered text carries `search cut`.
        id: "symbols.restricted_search_budget",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("search cut"),
            mutation: Mutation::NotYet(
                "the test was watched fail before the emission existed; the emission was not \
                 deleted afterwards and the row observed red",
            ),
            cited_test: "a_spent_search_budget_cuts_a_path_search_and_names_it",
        },
    },
    ProbeRow {
        id: "symbols.short_lang_budget",
        coverage: Coverage::Untested(
            "the shortened per-language budget applied after a recent timeout is the same bound \
             as symbols.per_lang_budget on the same leg, and reaching it needs the same \
             multi-second multi-language fixture no test in the suite pays for",
        ),
    },
    ProbeRow {
        id: "symbols.per_lang_budget",
        coverage: Coverage::Untested(
            "the per-language time budget in search_project_symbols has no test reference; \
             reaching it needs a multi-second multi-language fixture no test in the suite \
             pays for",
        ),
    },
    ProbeRow {
        id: "symbols.body_cap",
        coverage: Coverage::Untested(
            "no test references the symbol-body truncation cap in finalize_search_results \
             or drives a returned body past it",
        ),
    },
    ProbeRow {
        id: "symbols.container_inline_lines",
        coverage: Coverage::Untested(
            "no test references focus_single_symbol's container-inline-lines cap or drives \
             a container past it",
        ),
    },
    // -- src/tools/symbol/list_overview.rs --
    ProbeRow {
        id: "symbols.overview_files",
        coverage: Coverage::Untested(
            "no directory-overview test seeds enough files to reach LIST_SYMBOLS_MAX_FILES",
        ),
    },
    ProbeRow {
        id: "symbols.overview_single_file",
        coverage: Coverage::Untested(
            "the only related test declares its own local SINGLE_FILE_CAP fixture constant \
             and calls OutputGuard::cap_items directly rather than list_overview, so it \
             tests a decoupled fixture, not the shipped constant",
        ),
    },
    ProbeRow {
        id: "symbols.overview_single_file_flat",
        coverage: Coverage::Untested(
            "two related tests exist, and neither exercises the shipped list_overview \
             capping path: symbols_overview_flat_cap_triggers_on_symbol_with_many_children \
             re-implements the greedy-capping loop locally instead of calling \
             list_overview, so a break in the production logic would not fail it, and \
             symbols_overview_flat_cap_not_triggered_for_leaf_heavy_symbols only confirms \
             a fixture safely under the cap",
        ),
    },
    ProbeRow {
        id: "symbols.overview_subdirs",
        coverage: Coverage::Untested(
            "no directory-overview test seeds enough subdirectories to reach \
             LIST_SYMBOLS_MAX_SUBDIRS",
        ),
    },
    // -- src/librarian/adapter.rs --
    ProbeRow {
        id: "librarian.summary_items",
        coverage: Coverage::Untested(
            "no test references matched_items_summary's item cap or seeds enough matched \
             items to reach it",
        ),
    },
    ProbeRow {
        id: "librarian.summary_title",
        coverage: Coverage::Untested(
            "the only related assertion is a substring check that is monotone under \
             widening — it would pass identically if the title-length cap were removed",
        ),
    },
    ProbeRow {
        id: "librarian.summary_headings",
        coverage: Coverage::Untested(
            "no test references section_headings_summary's heading cap or drives a \
             section list past it",
        ),
    },
    // -- src/librarian/preview/plan.rs --
    ProbeRow {
        // Reported ARGUABLE by the Task 5c census and ruled NO-CITE: the obvious citation
        // resolves to a DIFFERENT cap's test. This row is why
        // `probed_rows_cite_a_real_test` now refuses an ambiguous `cited_test` outright
        // (`IC-6`'s *no disambiguator* half) rather than taking the first match.
        id: "preview.plan_headings",
        coverage: Coverage::Untested(
            "`MAX_HEADINGS` is exercised past its bound by `heading_truncation_is_signaled` \
             (`src/librarian/preview/plan.rs`, its `tests` module, 25 headings vs 20), which asserts the \
             marker on production output from `headings::stamp_truncation`. It is not \
             citable: that function name is declared identically in \
             `preview/default.rs:57`, `preview/plan.rs` (`tests` module) and `preview/spec.rs:76`, and \
             the gate resolves a `cited_test` by first match in `git ls-files src` order, \
             so the citation would bind to `default.rs:57` — the test for the \
             sibling `preview.default_headings` row. Citable as soon as one of the three \
             is given a distinguishing name.",
        ),
    },
    ProbeRow {
        // Was `NoMarker` (docs/issues/2026-10-16-plan-preview-open-next-and-task-text-cut-without-a-marker.md):
        // the cut now stamps `tasks.open_next_truncated` + `tasks.open_total` in `extract`,
        // `src/librarian/preview/plan.rs`.
        //
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 5 open tasks against `OPEN_NEXT_LIMIT` 3; the one-over boundary is
        // pinned by `open_next_cut_by_exactly_one_task_is_still_signaled`.
        id: "preview.plan_open_next",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.tasks.open_next_truncated"),
            mutation: Mutation::Killed,
            cited_test: "open_next_cut_is_signaled_with_the_true_open_count",
        },
    },
    ProbeRow {
        // Was `NoMarker` (same issue file): `truncate_task_text` now appends `…` to a cut
        // task, `src/librarian/preview/plan.rs`.
        //
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds a task of `TASK_TEXT_MAX` + 50 characters; the character-vs-byte and
        // one-over boundaries are pinned by `a_task_one_character_over_the_limit_is_cut_and_marked`
        // and `a_multibyte_task_within_the_character_limit_is_not_marked_as_cut`.
        id: "preview.plan_task_text",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("…"),
            mutation: Mutation::Killed,
            cited_test: "a_cut_task_text_ends_with_an_ellipsis",
        },
    },
    // -- src/librarian/tools/doctor.rs --
    ProbeRow {
        id: "doctor.listed_roots",
        coverage: Coverage::Untested(
            "none of the outside_managed_roots_* tests seed more than the 5-root \
             MAX_LISTED cap; the closest fixture seeds a single no-root row, an \
             unrelated case",
        ),
    },
    ProbeRow {
        // A suppression FLOOR that drops ROWS OF THE RESULT (doctor's worklist entries below
        // it), which is what makes it a `RESULT_CAP` at all: a floor that merely gates an
        // advisory beside a whole result withholds nothing from it (see
        // `context.attestation_exposure`, `NOT_A_CAP`). The floor is deliberate; it now
        // counts what it dropped, per check and split by whether the active scope would
        // have shown the candidate, in `summary.below_exposure_floor.{in_scope,out_of_scope}`,
        // and names the population the count ranges over. The cited test has no active
        // project (everything in scope); `call_splits_the_withheld_count_by_the_active_scope`
        // is the project-rooted case that pins the split.
        // docs/issues/archive/2026-10-16-doctor-exposure-floor-drops-worklist-rows-without-a-count.md
        id: "doctor.exposure_threshold",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.summary.below_exposure_floor.in_scope"),
            mutation: Mutation::Killed,
            cited_test: "call_counts_the_candidates_the_exposure_floor_withheld_and_names_its_scope",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds a 480-CHARACTER caveat against the 240-character cap (the repeated
        // unit is 4 chars / 9 bytes, x120). Marker written by production at
        // `src/librarian/tools/doctor.rs:4445`.
        id: "doctor.caveat_chars",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("…"),
            mutation: Mutation::Killed,
            cited_test: "a_long_caveat_is_truncated_without_splitting_a_character",
        },
    },
    ProbeRow {
        // Added 2026-09-10 with the `doctor` per-project isolation merge, which is what
        // introduced the constant: `OUTSIDE_ROOTS_DISPLAY_LIMIT` collapses
        // `outside_roots_by_project` to its ten highest-count roots at every scope below
        // `all`. The cited test seeds FOURTEEN roots against that ten-root cap, so the
        // bound is genuinely crossed rather than merely configured.
        //
        // The marker is the elision COUNT beside the capped map, not the map itself — the
        // distinction `index_state.skipped_sample` records as a finding. And
        // `catalog_health.outside_roots_total` stays exact and unconditional at every
        // scope, so a caller is handed both the total and the shortfall.
        id: "doctor.outside_roots_display",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.catalog_health.outside_roots_elided"),
            mutation: Mutation::Killed,
            cited_test: "outside_roots_by_project_collapses_to_the_top_ten_by_count",
        },
    },
    // -- src/tools/format.rs --
    ProbeRow {
        id: "format.shape_keys",
        coverage: Coverage::Untested(
            "no test seeds an OBJECT with more than MAX_KEYS keys to drive describe_payload_shape's \
             key line past its bound; its '… +N more' marker exists, so a test is writable. \
             Covers the object branch only: the array branch's `item keys:` cut is \
             format.shape_item_keys",
        ),
    },
    ProbeRow {
        // Split from `format.shape_keys` (2026-10-17) while it still printed no count; fixed
        // the same day (`docs/issues/2026-10-17-describe-payload-shape-item-keys-cut-without-a-count.md`):
        // the array branch's `item keys:` line now ends `, … +N more entries` when the first
        // item has more than MAX_ITEM_KEYS keys. The cited test seeds THIRTY keys and asserts
        // the marker on the `item keys:` line itself, and that exactly 24 keys stay silent.
        // Mutation: deleting the marker emission (the `if first.len() > keys.len()` push)
        // reds the cited test.
        id: "format.shape_item_keys",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more entries"),
            mutation: Mutation::Killed,
            cited_test: "describe_payload_shape_counts_item_keys_past_the_cap",
        },
    },
    ProbeRow {
        // Was `NoMarker` until `docs/issues/2026-10-16-describe-payload-shape-drops-scalars-without-a-count.md`:
        // an over-length string was filtered out of the scalar line with no count. The line
        // now ends `… +N more entries`, and the cited test seeds a 60-byte string (admitted)
        // beside a 61-byte one (dropped) with FOUR scalar candidates against a cap of eight,
        // so only this bound can bite. Mutation: dropping `too_long` from `cap_scalars`' count
        // reds the cited test, and so does zeroing it at the top-level call. The nested
        // (`flat_scalars`) call site is NOT exercised by this test — that site is killed by
        // `describe_payload_shape_counts_what_it_drops_inside_a_nested_object`.
        id: "format.shape_scalar_len",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more entries"),
            mutation: Mutation::Killed,
            cited_test: "describe_payload_shape_counts_over_length_scalars_it_drops",
        },
    },
    ProbeRow {
        // Was `NoMarker` until the same fix: `.take(MAX_SCALARS)` cut every scalar past the
        // eighth silently. The cited test seeds ELEVEN short numbers (none over-length, so
        // only the count cap bites) and asserts the line ends `… +3 more entries`. Mutation:
        // dropping the `cut` term from `cap_scalars`' count reds it.
        id: "format.shape_scalars",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more entries"),
            mutation: Mutation::Killed,
            cited_test: "describe_payload_shape_counts_scalars_past_the_cap",
        },
    },
    // -- src/tools/symbol/references.rs --
    ProbeRow {
        id: "references.probe_positions",
        coverage: Coverage::Untested(
            "no test references resolve_binding_by_position's position-probe cap by name \
             or drives it past its threshold",
        ),
    },
    ProbeRow {
        // Reclassified from `NoMarker`: `corroborate_with_cap` now reports a walk the cap
        // stopped with candidates left (`CorroborationScan::cut_short_at`) and `References`
        // turns an empty-but-unfinished scan into a `completeness_warning`. Driven red
        // against the pre-fix code by the cited test (5,001 files, one past the cap).
        // docs/issues/2026-10-16-references-corroboration-scan-cap-yields-a-false-zero.md
        id: "references.corroborate_files_scan",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("stopped after 5000"),
            mutation: Mutation::Killed,
            cited_test: "references_zero_from_a_corroboration_scan_that_hit_its_cap_is_warned",
        },
    },
    ProbeRow {
        id: "references.corroborate_hits",
        coverage: Coverage::Untested(
            "no test references corroborate_zero_references's hit cap or seeds enough \
             corroborating hits to reach it",
        ),
    },
    // -- src/librarian/tools/audit_doc_refs/mod.rs --
    ProbeRow {
        // Verified against `enforce_file_cap` in
        // `src/librarian/tools/audit_doc_refs/mod.rs`: exceeding this cap is a LOUD
        // `RecoverableError` refusal, not a silent truncation — the opposite of the
        // false-zero failure mode `audit_doc_refs.basename_index` named before its fix. The
        // existing `glob_explosion_returns_recoverable` test drives the cap past its
        // bound (`enforce_file_cap(5, 1)`) and asserts `msg.contains("cap") &&
        // msg.contains('5')` — NOT "glob matched" (that phrase is unasserted
        // production text at `mod.rs:930`; a prior version of this row cited it in
        // error). "cap" is the only substring the test actually pins; it composes
        // unmodified into `call()`'s response via `?`.
        id: "audit_doc_refs.files",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("cap"),
            mutation: Mutation::Killed,
            cited_test: "glob_explosion_returns_recoverable",
        },
    },
    ProbeRow {
        // Was `NoMarker` until the 2026-10-17 fix of
        // `docs/issues/2026-10-16-audit-doc-refs-basename-index-cap-reports-existing-files-missing.md`:
        // an index that stopped at the cap resolved fewer refs and the un-indexed tail's
        // refs came back `Missing`, a claim of absence about files that exist. The walk now
        // reports whether it left a FILE out, and `try_basename_fallback` turns a bare-basename
        // miss on such an index into `Unknown` (`basename_index_truncated`).
        //
        // The cap is driven past its bound through `call_with_index_cap` (the injectable seam;
        // the env override `LIBRARIAN_AUDIT_MAX_INDEXED_FILES` is read only in `call`, so no
        // `set_var`). The marker is `scan_meta.basename_index_truncated`, the flag beside the
        // capped result; the cited test also asserts the refs are not `missing`.
        //
        // Mutation, 2026-10-17: (a) the `"basename_index_truncated"` key dropped from
        // `build_response` -> the cited test red at its `scan_meta` assertion; (b) the
        // truncated arm of `try_basename_fallback` disabled -> the cited test AND
        // `resolver_basename_miss_on_truncated_index_is_unknown_not_missing` red. Both reverted.
        id: "audit_doc_refs.basename_index",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.scan_meta.basename_index_truncated"),
            mutation: Mutation::Killed,
            cited_test: "existing_file_beyond_index_cap_is_not_reported_missing",
        },
    },
    // -- src/librarian/tools/audit_log.rs --
    ProbeRow {
        id: "audit_log.default_limit",
        coverage: Coverage::Untested(
            "no test omits limit while seeding more rows than the default; the largest \
             seeded corpus in any audit_log test is a handful of rows",
        ),
    },
    ProbeRow {
        id: "audit_log.max_limit",
        coverage: Coverage::Untested(
            "no test requests a limit anywhere near the max; limit-testing tests use \
             small explicit overrides",
        ),
    },
    // -- src/librarian/tools/context.rs --
    ProbeRow {
        // The qualitative claim — "none of the omitting fixtures approach the ceiling" — does
        // NOT hold for one test:
        // `a_neighbourhood_that_does_not_fit_whole_is_excerpted_rather_than_dropped`
        // (`context_derived_tests.rs`, no `max_tokens` override) seeds six ~3000-byte neighbours
        // (18000 bytes total) against the 16000-byte default `char_cap` (`max_tokens * 4`) threaded
        // straight into the entry pack, and asserts `v["overflow"]["packing"] == "excerpted"` — a
        // value `assemble_entry_pack` itself writes (`if excerpted { "excerpted" } else { "whole"
        // }`), not a test-side reconstruction. If DEFAULT_MAX_TOKENS were raised enough to fit
        // 18000 bytes under budget, or the cap bypassed, `packing` would read "whole" and this
        // assertion would fail — so the default value is caller-visibly mutation-sensitive through
        // this one fixture. The other omitting call sites build content far under the 16000-byte
        // ceiling — this is the one exception, not the rule.
        id: "context.max_tokens",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.overflow.packing"),
            mutation: Mutation::Killed,
            cited_test: "a_neighbourhood_that_does_not_fit_whole_is_excerpted_rather_than_dropped",
        },
    },
    // -- src/librarian/tools/find.rs --
    ProbeRow {
        id: "artifact.find_limit",
        coverage: Coverage::Untested(
            "the only related test (clamps_oversized_limit) seeds a single row, which \
             cannot discriminate a working clamp from none; a sibling test drives a \
             different, smaller-granularity overflow signal on a 3-row corpus, not this \
             500-item clamp",
        ),
    },
    ProbeRow {
        id: "artifact.find_offset",
        coverage: Coverage::Untested(
            "no test references the offset cap by name; only the definition and one \
             production use site exist",
        ),
    },
    // -- src/librarian/tools/get.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 605 lines against `SOFT_CAP_LINES` 500. Marker written by production
        // at `src/librarian/tools/get.rs:748-752`.
        id: "artifact.get_lines",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.overflow.shown_lines"),
            mutation: Mutation::Killed,
            cited_test: "full_true_triggers_overflow_over_cap",
        },
    },
    ProbeRow {
        id: "artifact.get_overflow_headings",
        coverage: Coverage::Untested(
            "no test drives the top-level-heading list inside the overflow hint past its \
             own cap; existing overflow tests use a three-heading fixture",
        ),
    },
    // -- src/librarian/tools/link_scan/mod.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 51 findings against `FINDINGS_CAP` 50. Marker written by production
        // in `src/librarian/tools/link_scan/derived_report.rs` (`counts.truncated`).
        id: "link_scan.findings",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.counts.truncated.dangling"),
            mutation: Mutation::Killed,
            cited_test: "counts_flags_truncation_per_finding_array_when_the_cap_is_exceeded",
        },
    },
    // -- src/prompts/mod.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds ~1,006 chars against a DYNAMIC budget of 302 (2048 ceiling - 48
        // margin - 1698 static prefix; the fixture's char count was verified with
        // `wc -m`, not eyeballed). Marker written by production at
        // `src/prompts/mod.rs:422` (the census recorded `:414`; an 8-line drift since,
        // re-verified at `9b40742d`).
        //
        // MARKER NARROWED, 2026-09-03 (Task 6). This row carried `TextContains("trimmed")`
        // and a note that the citation was NOT DISCRIMINATING as the gate reads it:
        // deleting the cited marker assertion — `rendered.contains("status trimmed: ")` at
        // `mod.rs:1285` — left `probed_rows_cite_a_real_test` GREEN, because a later
        // assertion in the same body carries the literal `trimmed` inside its OWN
        // condition, `assert!(!block.contains("trimmed"), ...)` at `:1303`. The row was
        // therefore certifiable by an assertion that the marker is ABSENT from a different
        // channel — the inverse of what `Coverage::Probed` claims. That is
        // `assertion_lines`' documented cross-assertion laxity for `TextContains`, with a
        // LIVE instance rather than a hypothetical one.
        //
        // The narrowing to `TextContains("status trimmed: ")` is independently the more
        // accurate marker, not a fix aimed at the gate: `SHORT_NOTE` (`mod.rs:385`) reads
        // "status trimmed to fit…" with NO COLON, so the colon-space form is the only
        // marker that tells the `trim_note` writer (`:422`) apart from its fallback.
        // `TextContains("trimmed")` cannot distinguish the two production paths at all.
        //
        // BOTH DIRECTIONS MEASURED at `9b40742d`, and they are different questions:
        //   - stale marker `"trimmed"`, cited assertion at `:1284-1287` deleted -> gate
        //     `probed_rows_cite_a_real_test` GREEN (1 passed). The defect, reproduced.
        //   - narrowed marker, same assertion deleted -> gate RED, naming this row.
        //   - narrowed marker restored, production `:422` suppressed
        //     (`format!("- ({list})\n")`) -> cited test `a_trim_names_what_it_dropped` RED
        //     at `mod.rs:1284`, "the note must name the losses, not just announce one".
        // The first two prove the CITATION is wired (Task 5c's direction); the third proves
        // the TEST catches the marker disappearing (this task's). Hence `Mutation::Killed`.
        id: "prompts.client_instructions_chars",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("status trimmed: "),
            mutation: Mutation::Killed,
            cited_test: "a_trim_names_what_it_dropped",
        },
    },
    ProbeRow {
        // Reported ARGUABLE by the Task 5c census and ruled NO-CITE: promoting it would
        // certify a marker no caller can observe. `Coverage::Probed` claims the marker
        // ARRIVES, and through the tool surface this one cannot. The trigger that makes
        // it live is annotated at the segment site (`build_project_status_segments` in
        // `src/prompts/mod.rs`), not here — that is where someone would fire it.
        id: "prompts.trim_note_names",
        coverage: Coverage::Untested(
            "`MAX_NAMED_DROPS` (3) caps the labels `trim_note` lists \
             (`src/prompts/mod.rs:405-412`), but its only production caller \
             `fit_dynamic_block` draws labels from non-`Anchor`, non-`Substitutable` \
             segments and exactly one such segment exists (`custom instructions`, \
             `StatusPriority::UserAuthored`, `mod.rs:242`), so `labels.len() <= 1` and the \
             `+2 more` branch cannot be reached through `build_server_instructions`. \
             `the_trim_note_caps_the_names_it_lists` (`mod.rs:1341`) drives the primitive \
             itself past the cap and asserts the marker, so this becomes citable the \
             moment a second droppable persistent segment exists — **and that is the \
             trigger to watch, not this row.**",
        ),
    },
    // -- src/tools/grep.rs --
    ProbeRow {
        // The cited test drives a zero budget (the deterministic stand-in for a tree too big
        // to finish) through both modes and asserts the rendered text carries `walk cut`.
        // Mutation: not run, so `NotYet` rather than a claim.
        id: "grep.walk_budget",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("walk cut"),
            mutation: Mutation::NotYet(
                "the walk_cut emission was not deleted and the row observed red",
            ),
            cited_test: "a_spent_walk_budget_cuts_the_walk_and_names_it_in_both_modes",
        },
    },
    ProbeRow {
        // BOUND: the cited test makes a sparse file one byte over `MAX_FILE_BYTES` (64 MiB) whose
        // leading text carries the pattern, so a search that opened it would list it. Marker
        // written by `format_grep` from the `skipped_large` count.
        id: "grep.max_file_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("not searched"),
            mutation: Mutation::Killed,
            cited_test: "a_file_over_the_cap_is_skipped_and_named_in_both_modes",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds a 50,013 B SINGLE line against `MAX_MATCH_BYTES` 2,000. Marker
        // written by production at `src/tools/grep.rs:825`.
        id: "grep.match_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("truncated"),
            mutation: Mutation::Killed,
            cited_test: "grep_marks_a_clamped_line_instead_of_silently_cutting",
        },
    },
    ProbeRow {
        id: "grep.total_bytes",
        coverage: Coverage::Untested(
            "the only candidate test's total stays under budget from the sibling \
             per-match MAX_MATCH_BYTES clamp alone (5×~2KB≈10KB), never approaching the \
             60KB total cap — it cannot prove MAX_TOTAL_MATCH_BYTES itself engages",
        ),
    },
    // -- src/workspace.rs --
    ProbeRow {
        id: "workspace.scan_depth",
        coverage: Coverage::Untested(
            "the only related test (max_depth_limits_discovery) drives discover_projects's \
             own externally-parameterized max_depth argument, a different function from \
             scan_languages_by_dominance whose internal constant is not injectable",
        ),
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // fills `FILE_CAP` 1000 with `.rs` files and leaves `z.py` over; the exactness test
        // `a_scan_that_reaches_every_file_before_the_cap_is_not_partial` pins the boundary
        // (999 + `z.py` is whole). The marker is a field of `project_hints` in the activation
        // response, written by production in `probe_project_hints`. Mutation: killed.
        id: "workspace.scan_files",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.language_scan_partial"),
            mutation: Mutation::Killed,
            cited_test: "a_scan_cut_by_the_file_cap_says_so_in_the_project_hints",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // writes 20_001 unrecognised files ahead of one `.rs` file, one over `VISIT_CAP`
        // 20_000. Same marker as `workspace.scan_files`. Mutation: killed.
        id: "workspace.scan_visits",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.language_scan_partial"),
            mutation: Mutation::Killed,
            cited_test: "language_scan_stops_after_the_visit_cap_on_a_tree_of_unrecognised_files",
        },
    },
    // -- src/librarian/derived/chunk.rs --
    ProbeRow {
        id: "catalog.semantic_k",
        coverage: Coverage::Untested(
            "the only related test asserts a zero-widenings result over a tiny seeded \
             corpus and never drives the candidate pool near the K_CAP threshold",
        ),
    },
    // -- src/cli/boxes/open.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // seeds 20 boxes of 200-character summaries, a 3,000-byte index paragraph and 30 hot
        // entries, which pass `ROOT_VIEW_CAP` 4,000. Marker written by production in
        // `open_root` (`… N more boxes (codescout box --json)`). Mutation re-run after the
        // bound-everything change (the marker emission disabled with `&& false`): the cited test
        // went red. A text that is still over the cap with no box line left is cut by
        // `fit_to_cap`, whose closing line says `capped`; the tests of that path are
        // `fit_to_cap_cuts_on_a_line_boundary_keeps_the_head_and_says_so` and the `hold_the_cap`
        // cases.
        id: "box_root.view_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more boxes"),
            mutation: Mutation::Killed,
            cited_test: "the_root_view_fits_the_cap_on_a_heavy_tree",
        },
    },
    ProbeRow {
        // BOUND: the cited test seeds 30 open runtime entries against `ROOT_HOT_LINES` 8. The
        // first line of the ledger section says how many of how many (`8 of 30 hot`), written
        // by production in `open_root`.
        id: "box_root.hot_lines",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("8 of 30 hot"),
            mutation: Mutation::Killed,
            cited_test: "the_root_view_says_how_many_hot_entries_it_shows_of_how_many",
        },
    },
    // -- src/librarian/preview/default.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 26 headings against `MAX_HEADINGS` 20. Marker written by production
        // at `src/librarian/preview/headings.rs:93`.
        //
        // UNIQUENESS: the semantically obvious citation here is
        // `heading_truncation_is_signaled`, which is declared THREE times in tracked
        // `src/` (`preview/default.rs:57`, `plan.rs` `tests` module, `spec.rs:76`). The uniquely
        // named sibling below is cited instead; see the `preview.plan_headings` row for
        // why the collision is disqualifying rather than merely untidy.
        id: "preview.default_headings",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.headings_truncated"),
            mutation: Mutation::Killed,
            cited_test: "a_truncated_preview_still_names_its_final_heading",
        },
    },
    // -- src/librarian/preview/memory.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 300 chars against `OBSERVATION_TEXT_MAX` 200. Marker written by
        // production at `src/librarian/preview/memory.rs:50`.
        id: "preview.observation_text",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("…"),
            mutation: Mutation::Killed,
            cited_test: "observation_text_truncated_to_limit",
        },
    },
    // -- src/librarian/preview/spec.rs --
    ProbeRow {
        id: "preview.spec_headings",
        coverage: Coverage::Untested(
            "the only test for this module (extracts_headings_and_summary) seeds 2 \
             headings, far under the 20-item cap — never proven the cap engages, unlike \
             its sibling preview.default_headings/preview.plan_headings",
        ),
    },
    // -- src/librarian/preview/summary.rs --
    ProbeRow {
        id: "preview.summary_chars",
        coverage: Coverage::Untested(
            "no test references the summary character cap or seeds a summary paragraph \
             long enough to reach it",
        ),
    },
    // -- src/librarian/tools/tracker_design.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 10 trackers against `EXISTING_TRACKERS_CAP` 5. Marker written by
        // production at `src/librarian/tools/tracker_design.rs:666`.
        id: "tracker_design.existing_trackers",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.existing_trackers_overflow_hint"),
            mutation: Mutation::Killed,
            cited_test: "overflow_hint_when_above_cap",
        },
    },
    // -- src/librarian/tools/workspace_state_at.rs --
    ProbeRow {
        // The marker IS reached by a real test that drives the cap past its bound; it is
        // read through `.expect()` rather than an assertion macro, so `assertion_lines`
        // never opens a block on it. A test change would make this citable — which is
        // not the same thing as an existing citation, and 5c does not write tests.
        id: "workspace_state_at.rows",
        coverage: Coverage::Untested(
            "`MAX_ROWS` (200) bounds the `find` call at \
             `src/librarian/tools/workspace_state_at.rs:152` and the overflow signal is \
             written at `:231`. `cap_returns_hint` (`:339`) seeds 250 artifacts and \
             reaches that branch, but reads the signal through a `let` + `.expect()` at \
             `:358-360` — not an assertion macro — and its only assert conditions are \
             `arts.len() <= MAX_ROWS` and `more >= 50`. No assertion condition anywhere in \
             tracked `src/` names both `hints` and `more_in_scope`, so the marker is not \
             certifiable today. Hoisting the presence check into an `assert!` would make \
             it citable; that is a test change, not an existing citation.",
        ),
    },
    // -- src/lsp/client.rs --
    ProbeRow {
        id: "lsp.did_open_size",
        coverage: Coverage::Untested(
            "no test references the did_open payload-size cap by name or drives a \
             document body past it",
        ),
    },
    // -- src/lsp/mod.rs --
    ProbeRow {
        // Task 5a's comment cited ONE test, but that test never drives the real
        // first-call-time-budget cap: `format_overview_symbols_file_mode_warming_marker`
        // (display.rs:548-565) hand-builds a JSON value with `"lsp": "warming"` already
        // set and asserts the renderer embeds "[lsp warming]" in the rendered text — it
        // never calls the code path that decides whether the first-call time budget
        // elapsed (`src/lsp/mod.rs`'s cold-start race). This is the render-only half of
        // the same gap `markdown.headings_hard_cap` has above: a marker-rendering test
        // standing in for a cap-driving one. `Coverage::Probed` requires a test that
        // drives the cap past its bound AND asserts the marker; this one only does the
        // latter, against a synthetic already-tripped input. Reclassifying to `Untested`.
        id: "lsp.first_call_budget",
        coverage: Coverage::Untested(
            "Task 5a's Probed claim (marker TextContains(\"[lsp warming]\")) cited \
             format_overview_symbols_file_mode_warming_marker, which asserts the renderer \
             embeds the marker given an already-synthetic `\"lsp\": \"warming\"` input — \
             it never drives the real first-call-budget race past its bound; no test \
             today does both",
        ),
    },
    // -- src/retrieval/index_state.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 30 entries against `SKIPPED_SAMPLE_CAP` 20. Marker written by
        // production at `src/retrieval/index_state.rs:278`.
        //
        // MARKER NOTE, flagged not fixed: `$.last_sync_skipped.sample` is not literally a
        // nested path — the serde field is the FLAT `last_sync_skipped_sample`, with
        // `last_sync_skipped_count` beside it. The gate's per-segment substring check
        // passes either way and the cited test asserts both fields. Task 5a owns the
        // marker string; it is recorded here rather than silently re-derived.
        //
        // TASK 6 MUTATION FINDING, 2026-09-03 — the only row of the 18 not killed as
        // declared, and the reason is the marker, not the test. Every other row's marker
        // names a DISCLOSURE field emitted beside the capped payload, so deleting it
        // leaves the truncation in place and the result silently capped — the mutation
        // this task runs. Here the declared marker names the capped PAYLOAD itself:
        // `index_state.rs:278` IS `last_sync_skipped_sample`, so no edit to that line
        // suppresses a marker while leaving the cap standing. The disclosure is the
        // sibling `last_sync_skipped_count` at `:277`, which the declared JsonPath does
        // not name. Suppressing THAT (`skipped.len()` ->
        // `skipped.iter().take(SKIPPED_SAMPLE_CAP).count()`, so the count agrees with the
        // capped sample and the result reads as complete) DOES red the cited test at
        // `index_state.rs:629` — "count must stay exact even when the sample is capped",
        // left 20 right 30. So the test does observe disclosure loss; the row is left
        // NotYet because that is a mutation of a line the marker does not declare, and
        // tuning the mutation until it reds is exactly what this task must not do.
        id: "index_state.skipped_sample",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.last_sync_skipped.sample"),
            mutation: Mutation::NotYet(
                "the declared marker names the capped payload, not a disclosure beside it: \
                 `index_state.rs:278` IS the `last_sync_skipped_sample` field, so no edit \
                 there suppresses a marker while leaving the cap in place. Suppressing the \
                 real disclosure — the sibling `last_sync_skipped_count` at `:277` — does \
                 red the cited test at `index_state.rs:629` (left 20, right 30), but that \
                 line is not what this row's marker declares. Citable as Killed once the \
                 marker is re-declared onto `last_sync_skipped_count`; that is a marker \
                 change, which Task 5a owns",
            ),
            cited_test: "last_sync_skipped_sample_is_capped_but_count_stays_exact",
        },
    },
    // -- src/symbol/edit.rs --
    ProbeRow {
        id: "rename.text_sweep_file_bytes",
        coverage: Coverage::Untested(
            "no test references the text-sweep file-size cap by name or drives a \
             matched file past it",
        ),
    },
    // -- src/tools/command_summary.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 202 stderr lines against `STDERR_SUMMARY_LINE_BUDGET` 20. The sibling
        // BYTE budget does NOT bind there (202 short `Compiling …` lines, ~500 B kept of a
        // 2,000 B ceiling), so the line cap is what this row's evidence isolates. Marker
        // written by production in `summarize_stderr`.
        id: "command_summary.stderr_tail_lines",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("--- stderr TAIL:"),
            mutation: Mutation::Killed,
            cited_test: "summarized_stderr_keeps_the_tail_and_drops_the_head",
        },
    },
    ProbeRow {
        // BOUND: the cited test seeds ONE 200 KB line, which satisfies the 20-line budget
        // outright — so only the byte ceiling can bind, and the two caps are isolated from
        // each other by construction rather than by argument.
        id: "command_summary.stderr_tail_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("--- stderr TAIL:"),
            mutation: Mutation::Killed,
            cited_test: "summarized_stderr_bounds_a_single_enormous_line_by_bytes",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds ONE 95,000 B line through `RunCommand`'s real `call_content` surface
        // against `GENERIC_FIELD_BYTE_BUDGET` 2,000 — one line satisfies `HEAD_LINES +
        // TAIL_LINES` outright, so only the byte bound can bind. It drives the STDOUT
        // stream only; the stderr stream of the same constant is pinned by
        // `summarize_generic_bounds_a_huge_stderr_and_leaves_a_short_stdout_alone`, which
        // cannot be cited because its marker assertions live in a shared helper this gate's
        // body scan does not follow. Marker written by production in `util::text::elide_middle_escaped`.
        id: "command_summary.generic_field_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("bytes shown"),
            mutation: Mutation::Killed,
            cited_test: "a_huge_stdout_line_is_summarized_inline_not_rebuffered",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds ONE 60,000 B line inside a `failures:` block through `RunCommand`'s
        // real `call_content` surface against `FAILURE_FIELD_BYTE_BUDGET` 5,000. The field
        // has no line bound, so only the byte bound can bind. It drives `failures` only;
        // the `first_error` site of the same constant is pinned by
        // `a_huge_error_block_is_summarized_inline_not_rebuffered`,
        // which cannot also be cited because a row names ONE test. Marker written by
        // production in `util::text::elide_middle_escaped`.
        id: "command_summary.failure_field_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("bytes shown"),
            mutation: Mutation::Killed,
            cited_test: "a_huge_failure_line_is_summarized_inline_not_rebuffered",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // reads a 1,500-function source file whose symbol list is ~72 KB of JSON against
        // `SUMMARY_ENVELOPE_BUDGET` 9,000 (the target for the MEASURED envelope), through
        // `ReadFile.call_content`. A symbol list is an
        // ARRAY, so it is the array cut that binds there and its marker (`entries omitted`)
        // is what the row cites. The STRING cut of the same constant (`head`, `tail`,
        // `preview`, marker `bytes shown`) is pinned by
        // `a_file_of_few_very_wide_lines_is_summarised_inline_with_one_handle` and
        // `a_wide_config_preview_is_summarised_inline_with_one_handle`, which a row cannot
        // also cite. Marker written by production in `file_summary::cut_array_middle` and
        // carried into the hint by `read_full_file`. MUTATION (2026-10-05, 38 mutants, all
        // killed): R2 deletes the line that appends the cut note to the hint; the cited test
        // goes red.
        id: "file_summary.summary_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("entries omitted"),
            mutation: Mutation::Killed,
            cited_test: "a_source_file_with_many_symbols_is_summarised_inline_with_one_handle",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test seeds
        // a 1,000-unit heading (and sub-heading) in six content classes (ASCII, `"`, `\`, `\x01`,
        // `€`, a 4-byte emoji) against `HEADING_ECHO_CLIP` 200, through the real tool, and asserts
        // each echo in `section_map` and `breadcrumb` serializes to at most 200 B plus its quotes,
        // with its true raw length beside it as `h_bytes`. The unit is SERIALIZED bytes: a raw-byte
        // clip of `\x01` echoed 1,200 B, of `"` 398 B (measured 2026-10-06, before the re-unit).
        // An echo quoted inside another string (`next_actions`, the message) is clipped against
        // its doubly-escaped length (`clip_heading_embedded`), and the cited test asserts it
        // costs at most 200 B there too: before, `"` cost 396 B in `next_actions`.
        // Marker written by production in `read_markdown_single_heading`, from `clip_heading`.
        id: "read_markdown.heading_echo_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("h_bytes"),
            mutation: Mutation::Killed,
            cited_test: "a_control_char_heading_echo_is_clipped_in_escaped_bytes",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // passes a `json_path` (dot and bracket form, on a real JSON file and on a `@tool_*`
        // ref) and a `toml_key` (YAML and TOML) of 3, 6, 9 and 12 KB in seven content classes
        // (ASCII, `"`, `\`, `\x01`, `\x1b`, `€`, a 4-byte emoji) against `INPUT_ECHO_CLIP` 300,
        // through the real tool, and asserts one handle at most, no `@tool_*`, a response within
        // the limit and, for a real file's value over one page, a `next` chain (a route quoting
        // the key whole, or prose past the route floor) that reads the value to the end. Measured before the clip:
        // a 6 KB YAML key made a 12,287 B response with a `@file_*` and a `@tool_*` handle.
        // Marker written by production in `read_file::clip_input_echo` (`elide_middle_escaped`).
        // MUTATION (2026-10-06): `clip_input_echo` returning its input whole turns the cited
        // test red (two handles); so do `breadcrumb` leaving the droppable list and the
        // `@tool_*` arm echoing `jp` raw.
        id: "read_file.input_echo_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("the rest is the value you passed"),
            mutation: Mutation::Killed,
            cited_test: "an_overlong_json_path_or_key_echo_keeps_one_handle",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // misses a key in files of 5,000 keys (TOML tables, TOML scalars, a TOML table's
        // children, YAML) against `KEY_HINT_NAMES_BYTE_BUDGET` 2,250, through
        // `ReadFile.call_content`, and asserts the error body is under half the inline budget,
        // that the names shown plus the N of `(+N more not shown)` are the 5,000 the test wrote,
        // that the names shown are the first keys of the file in order, and that the last one
        // shown resolves. Measured before the cap: a 55,024 B hint, in an error body
        // `route_tool_error` renders whole. Marker written by production in
        // `file_summary::offered_names`.
        // MUTATION (2026-10-09): the budget compared with `>=`, the cost counted without its
        // separator, and the budget at a half (the unit test of the boundary or the cited test
        // turns red); the cap lifted by 100, the marker text without `not shown`, the count of
        // omitted names replaced by the count of all of them, and `offered_names` left out of the
        // TOML or the YAML hint (the cited test turns red).
        id: "file_summary.key_hint_names",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("more not shown"),
            mutation: Mutation::Killed,
            cited_test: "a_missing_key_in_a_huge_file_gets_a_capped_hint",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 250 lines against a 90-LINE budget (`BUFFER_QUERY_INLINE_CAP` 100
        // minus 10 lines already taken by stderr). The sibling BYTE budget was checked
        // separately and does NOT bind here (9,060 B available vs 5,760 B kept), so the
        // line cap is what this row's evidence isolates. Marker written by production at
        // `src/tools/run_command/output.rs:269`.
        id: "command_summary.buffer_query_lines",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.stdout_shown"),
            mutation: Mutation::Killed,
            cited_test: "run_command_buffer_only_short_stderr_gives_budget_to_stdout",
        },
    },
    // -- src/tools/run_command/output.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited
        // test seeds 25 stderr lines against `STDERR_BUDGET` 20. Marker written by
        // production at `src/tools/run_command/output.rs:272`.
        id: "run_command.stderr_lines",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.stderr_shown"),
            mutation: Mutation::Killed,
            cited_test: "run_command_buffer_only_stderr_gets_priority",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test seeds
        // ONE 50,009 B stderr line (a single line, so the 20-line `STDERR_BUDGET` cannot bind)
        // against `BUFFER_STDERR_BYTE_BUDGET` 2,000, in the `grep -c` arm. The other two
        // buffer-only arms call the same helper, `bound_buffer_stderr`; they are pinned by their
        // own tests and not cited because a row names one. Marker written by production in
        // `util::text::elide_middle_escaped`, called from `bound_buffer_stderr`.
        id: "run_command.buffer_stderr_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("bytes shown"),
            mutation: Mutation::Killed,
            cited_test: "a_short_buffer_query_bounds_a_wide_stored_stderr_by_bytes",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test runs a
        // red naming 150 dirty files (a 36,277 B answer on this fixture; 35,976 B on the probe repo's shorter paths) through `handle_successful_output`
        // against `WIP_AUTHORS_BYTE_BUDGET` 3,000. Nothing else bounds the field: it is sized by
        // files x peers. The exact-at-the-limit and one-byte-over edges are pinned by
        // `wip_authors_is_returned_whole_at_exactly_the_budget_and_cut_one_byte_over`, which a row
        // cannot also cite. The cited test returns early, printing why, when git or python3 is
        // absent; that is the repo's convention for the attribution engine. Marker written by
        // production in `util::text::elide_middle_escaped`, called from `bound_wip_authors`.
        id: "run_command.wip_authors_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("bytes shown"),
            mutation: Mutation::Killed,
            cited_test: "a_red_naming_many_dirty_files_carries_a_bounded_wip_authors",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test hands
        // `attach_partial_capture` a filter stderr of 5,000 units in four escape classes (ASCII,
        // `"`, `\x01`, `€`) beside a 1 MB stdout and a 600 B hint, and asserts the marker, both
        // ends kept, an escaped length within `FILTER_STDERR_BYTE_BUDGET` 500 and a response that
        // fits the inline limit. Nothing else bounds the field: it is whatever the filter wrote to
        // stderr. Marker written by production in `util::text::elide_middle_escaped`, called from
        // `bound_filter_stderr`.
        id: "run_command.filter_stderr_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("bytes shown"),
            mutation: Mutation::Killed,
            cited_test: "a_wide_filter_stderr_is_cut_behind_a_marker_and_the_response_fits",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test runs
        // `seq 1 620000 | grep 99999` (a 4,228,895-byte unfiltered stream: over the store limit and
        // under the capture FILE's `ulimit -f` bound, so the file holds it whole) through the real
        // tool against `CAPTURE_STORE_LIMIT_BYTES` 4 MiB and asserts `unfiltered_truncated`, the
        // count of the FULL capture (620,000), a kept count strictly between 600,000 and 620,000,
        // and the truncation sentinel as the stored handle's last line. Before the limit the cut
        // was `MAX_INLINE_TOKENS * 4` (10 KB): a 100,000-line stream kept ~2,200 lines. Marker
        // written by production in `attachments` from the `Truncation` that `store_capture` returns.
        id: "run_command.capture_store_bytes",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.unfiltered_truncated"),
            mutation: Mutation::Killed,
            cited_test: "a_capture_over_the_store_limit_is_cut_and_marked",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test writes
        // a capture file 2 MiB over `CAPTURE_READ_LIMIT_BYTES` (5 MiB) and asserts `read_capture`
        // returns exactly that many bytes with `cut` set, then, through `handle_successful_output`,
        // `unfiltered_truncated` and an `unfiltered_output_lines` equal to the lines READ (a lower
        // bound of the file's). The mutant `file.take(u64::MAX)` (the whole file read, as
        // `read_to_string` did) fails it (2026-10-22). Marker written by production in
        // `attachments` from the `Truncation` that `store_capture` returns.
        id: "run_command.capture_read_bytes",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.unfiltered_truncated"),
            mutation: Mutation::Killed,
            cited_test: "a_capture_file_over_the_read_limit_is_read_bounded_and_flagged",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test names
        // `JOBS_LISTED_MAX` + 4 live background jobs in one foreground command through the real
        // tool and asserts the first eight are listed in the command's order, the note counts the
        // other four, and the route parsed out of the note (`true @bg_…`), run for each omitted
        // handle, lists that job. The byte sweeps (`*_naming_many_large_jobs_*`, four shapes x seven
        // content classes x 3, 3 and 20 jobs) assert no shape lists more. Measured before the cap,
        // with no per-job clip: `echo hi` naming twenty 4 KB jobs was buffered whole under `@tool_*`
        // (83,427 B `buffered_bytes`). Marker written by production in `run_command::jobs_not_listed`.
        id: "run_command.jobs_listed",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("jobs this command names are not listed"),
            mutation: Mutation::Killed,
            cited_test: "jobs_past_the_cap_are_counted_and_listed_by_the_named_route",
        },
    },
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test runs one
        // job whose command is `HEAD` + 4 KB + `TAIL` in seven content classes (ASCII, `"`, `\`,
        // `\x01`, `\x1b`, `€`, a 4-byte emoji) through the real tool against `JOB_COMMAND_BYTES` 300
        // and asserts the marker, head and tail kept, and an escaped length within 12 bytes under the
        // budget. Measured before the clip: three 4 KB jobs made a pending acknowledgement buffered
        // under `@tool_*` (12,592 B `buffered_bytes`; 74,032 B for `\x01`), its `@ack_*` handle
        // visible only inside. Marker written by production in `util::text::elide_middle_escaped`,
        // called from `run_command::clip_job_command`.
        id: "run_command.job_command_bytes",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("the rest is the command that started this job"),
            mutation: Mutation::Killed,
            cited_test: "a_job_command_is_clipped_in_escaped_bytes_with_a_marker",
        },
    },
    // -- src/tools/symbol/call_graph/mod.rs --
    ProbeRow {
        // Reclassified from `NoMarker`: `lookup_pos_via_ts_workspace` now returns
        // `WorkspaceScan::Incomplete` for a walk the cap stopped with candidates left,
        // `lookup_pos` records the symbol, `CallGraph::call` puts a `completeness_warning`
        // in the result and `format_compact` renders it FIRST (so the overflow summary's
        // `truncate_compact` cannot cut it). The cited test drives `CallGraph::call` over
        // 5,001 files and asserts the production text ("stopped after 5000") in both the
        // JSON and the compact rendering. Mutation: deleting `attach_scan_incomplete` from
        // `CallGraph::call` reds it, as does dropping the `scan_coverage.merge` in
        // `lookup_pos` (re-observed 2026-10-17 after the coverage rewrite). It does NOT red
        // when the walk ignores `admit()`'s refusal and reads on: the disclosure lives in
        // `ScanBudget::admit`, so that bound (the cap as a performance guard) is held by
        // `the_cap_stops_the_walk_instead_of_only_reporting_it`.
        // docs/issues/2026-10-16-call-graph-workspace-scan-cap-returns-a-false-no-callers.md
        id: "call_graph.workspace_files_scan",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("stopped after 5000"),
            mutation: Mutation::Killed,
            cited_test: "call_graph_reports_a_caller_it_could_not_place_because_the_walk_hit_its_cap",
        },
    },
    // -- src/agent/build_check.rs --
    ProbeRow {
        // `errors_naming` no longer breaks the outer scan at MAX_RENDERED — it now counts
        // every matching diagnostic while only rendering the first three, so `total` can
        // exceed `hits.len()` and the gap has something to disclose. `render_notice`
        // needed no change: the disclosure is appended to the same string it already
        // wraps verbatim.
        // docs/issues/archive/2026-09-09-build-check-renders-three-of-n-compile-errors-with-no-count.md
        id: "agent_build_check.rendered_diagnostics",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("showing"),
            mutation: Mutation::Killed,
            cited_test: "at_most_three_errors_are_rendered",
        },
    },
    // -- src/librarian/tools/doctor.rs --
    ProbeRow {
        // The walk's ceiling is reached on every call in this repo: measured 2026-10-17,
        // 7,739 commits against 4,000, and the 4,000th/4,001st commit in `git log
        // --date-order` is ~51 days older than the 7-day cutoff (the 2026-09-09 figures,
        // 5,582 commits and a tail ~115 days back, are superseded). So the bare "ceiling
        // reached" is the ordinary state here and says nothing; the row's marker is
        // `walk_truncated`, which is `true` only when the ceiling bit while the last commit
        // read was still INSIDE the window. `walk_ceiling_reached` publishes the ordinary
        // state beside it. `paths_touched_since` returns a `TouchedWalk`; the cited test
        // drives `call()` over 4,002 in-window commits against the real 4,000 bound, and
        // `open_bug_cited_from_source_health_says_when_the_walk_was_truncated` injects a small
        // ceiling through `scan_open_bug_cited_from_source_walking` for the harmless side.
        // docs/issues/archive/2026-10-16-doctor-recently-touched-walk-returns-a-bare-set-at-its-cap.md
        id: "doctor.recently_touched_walk",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.catalog_health.open_bug_source_citations.walk_truncated"),
            mutation: Mutation::Killed,
            cited_test: "call_publishes_walk_truncated_when_the_production_ceiling_bites_in_the_window",
        },
    },
    // -- src/tools/memory/mod.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test reads
        // a topic through the real tool naming one real section and 100 absent ones, short (kept
        // 40, the other 60 counted under `missing_names_omitted`) and 1 KB wide (the kept list is
        // over the limit, so the measured `file_id` arm drops it and counts all 100 under
        // `missing_omitted`), and asserts one handle at most, no `@tool_*`, a response within the
        // limit and a hint route that reads the section. Before the cap the cited test failed on
        // its first case: no `missing_names_omitted`, and the short names echoed past forty.
        // Marker written by production in `memory::apply_sections_filter` (`with_keys`).
        // MUTATION (2026-10-07): `bounded_missing` keeping every name (`.take(usize::MAX)`) turns
        // the cited test red (100 names kept, not 40); so does `missing` never being dropped
        // from the measured `file_id` arm (12,246 B delivered with two handles).
        id: "memory.missing_names_kept",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("missing_names_omitted"),
            mutation: Mutation::Killed,
            cited_test: "a_read_naming_many_missing_sections_keeps_forty_and_counts_the_rest",
        },
    },
    // -- src/tools/memory/intent.rs --
    ProbeRow {
        // BOUND: the cited test files six matching entries in one box, embeds them, and reads the
        // box through the real `memory` tool with no `limit`: five come back with `has_more` true
        // and a `more_hint` naming `limit=10`; with `limit=10` all six come back and `has_more` is
        // false. Marker written by production in `memory::intent::boxes::box_query`, which asks
        // `doc(find)` for one entry past `limit` and also counts a page `doc` filled as "more may
        // match" (rows that are not entries can use up its room).
        // MUTATION (2026-11-19): `has_more` forced to `false` in `box_query` turns the cited test
        // red on its first `has_more` assertion; reverted.
        id: "memory.box_query_default_limit",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.has_more"),
            mutation: Mutation::Killed,
            cited_test: "a_box_query_past_its_default_limit_says_more_entries_match",
        },
    },
    // -- src/tools/output_buffer.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test lowers
        // the pool to its 1 MiB floor (`MIN_POOL_BYTES`; `MAX_POOL_BYTES` itself is 128 MiB, too
        // big for a unit test) and runs `seq 1 300000`, about 2 MB, through the real `RunCommand`.
        // The pool keeps a marked prefix, and `output_truncated` carries the kept and omitted line
        // counts. Marker written by production in `run_command/output.rs` (the summary arm); the
        // same notice reaches `call_content`'s `@tool_*` envelope in `core/types.rs`, driven by
        // `an_oversized_result_is_buffered_as_a_marked_prefix_and_the_envelope_says_so`.
        // MUTATION (2026-10-09, `scripts/mutation-probe.sh`): deleting either `output_truncated`
        // write turns its test red.
        id: "output_buffer.pool_bytes",
        coverage: Coverage::Probed {
            marker: Marker::JsonPath("$.output_truncated"),
            mutation: Mutation::Killed,
            cited_test: "an_oversized_output_is_a_marked_prefix_and_the_response_says_so",
        },
    },
    // -- src/tools/native_provenance_fence/holders.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test
        // starts `MAX_LISTED + 2` (14) real processes that hold the lock file open as their stdin,
        // then calls `describe`, the function that builds the text of a refused fence lock. The
        // text must say "and more". The same flag is also set when the 400 ms scan limit cuts the
        // search, so on a very busy machine the test can pass through that bound; it cannot pass
        // with the flag missing.
        // MUTATION (2026-11-09): making the cap branch of `processes_with_open` return `false`
        // for "cut" turned the cited test red, with twelve sleepers listed and no marker.
        id: "provenance_fence.holders_listed",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("and more"),
            mutation: Mutation::Killed,
            cited_test: "describe_says_and_more_when_more_processes_hold_the_file_than_it_lists",
        },
    },
    // -- src/tools/onboarding.rs --
    ProbeRow {
        // BOUND (the condition `probed_rows_cite_a_real_test` cannot check): the cited test scans
        // a folder of `CHECKOUTS_LISTED_MAX + 2` (12) unrelated repositories that use the name,
        // through `repo_name_block_for`, the function `onboarding` builds its `repo_name` block
        // with. The `checkouts.collisions` list must hold 10 paths and then the entry
        // "... and 2 more". Marker written by production in `capped`.
        // MUTATION (2026-11-12): removing the `items.push(format!("... and {more} more"))` in
        // `capped` turned the cited test red (10 entries listed, 11 expected) and the sibling
        // unit test of `render_checkouts` red as well.
        id: "onboarding.checkouts_listed",
        coverage: Coverage::Probed {
            marker: Marker::TextContains("... and 2 more"),
            mutation: Mutation::Killed,
            cited_test: "a_long_collision_list_is_capped_and_the_remainder_is_counted",
        },
    },
];
