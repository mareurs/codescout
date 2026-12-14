# Task 2 report: `codescout guide <topic>` CLI

Status: DONE_WITH_CONCERNS (one minor, below). Commit: `0e8dd5f9a feat(cli): codescout guide <topic> prints a public guide`.

## What I did
- `src/cli/guide.rs` (new): `GuideArgs { topic }`, `Outcome { code, stdout }`, `evaluate(&str) -> Outcome`, `run(GuideArgs) -> Result<()>` (sync; prints stdout, exits with code when non-zero). Module doc and the exit contract follow `hot_view.rs`.
- `evaluate`: a topic not in `PUBLIC_GUIDE_TOPICS` gives exit 2 and `NOT SHOWN — unknown guide topic '<t>'; topics: <PUBLIC_GUIDE_TOPICS.join(", ")>` (built from the constant, no literal list). A public topic with a body prints it (exit 0). `box` has no `topic_body`, so it gives `NOT SHOWN — the box guide is built per project: run codescout box help`.
- `src/cli/mod.rs`: `pub mod guide;`. `src/main.rs`: `Commands::Guide(codescout::cli::guide::GuideArgs)` with a doc comment stating the exit contract in the `HotView` style, plus the `run_main` arm.
- The brief's four tests are in `guide.rs` `mod tests` (rustfmt reflowed one assertion).

## RED
`scripts/with-slot.sh cargo test --lib cli::guide` with tests only: `error[E0425]: cannot find function 'evaluate' in this scope` ("could not compile `codescout` (lib test) due to 4 previous errors").

## GREEN
- `cargo test --lib cli::guide`: 4 passed.
- `cargo test --lib cli::` (the whole CLI module tree): 1637 passed, 0 failed, 1 ignored.
- `cargo test --test cli_hot_view --test cli_box` (the integration tests that run the built binary and the `Commands` surface; the only test files that mention `Commands::`/hot-view are these plus cli_trackers, which does not enumerate subcommands): 364 + 4 passed.
- `cargo clippy --all-targets -- -D warnings`: clean.
- `./bundled/fmt-mine.sh --check`: clean after `rustfmt --edition 2021 src/cli/guide.rs`.
- Live: `cargo run -q --bin codescout -- guide context-miner | head -3` first line `# Context miner`. `guide box`: stdout `NOT SHOWN — the box guide is built per project: run codescout box help`, exit 2. `guide nope`: `NOT SHOWN — unknown guide topic 'nope'; topics: box, scribe, context-miner`, exit 2.
- Note: bare `cargo run` fails (two binaries: `codescout`, `sync_project`); use `--bin codescout`. The brief's Step 4 command needs that flag.

## Self-review
- Public check runs before `topic_body`, so a registered non-public topic (`librarian`) is refused even though `topic_body` would serve it.
- The `None` arm for a public non-`box` topic is defensive; no test covers it (no such topic exists).
- Commit: staged and reviewed the diff of the three paths (all mine) before the pathspec commit; no peer files touched.

## Concerns
- No binary-level integration test (like `tests/cli_hot_view.rs`) proves the exit status reaches the process. I verified it by hand with the live runs above; the brief limits the commit paths to three files, so I did not add `tests/cli_guide.rs`. Say if you want it.
- I did not run the full gate (`scripts/gate.sh`), only the targeted tests above, per the shared-checkout instructions.

## Fix round 1 (commit a3f41758b)

Changes: `GetGuide::topic_text` is `pub(crate)` (visibility only, src/tools/guide.rs). `evaluate` calls it: `Some(text)` is exit 0 and the text; `None` is exit 2 with `NOT SHOWN — unknown guide topic '<t>'; topics: <PUBLIC_GUIDE_TOPICS.join(", ")>`. The false "built per project" sentence is gone from the module doc, the refusal (the arm no longer exists) and the `Commands::Guide` doc comment. The `has no body` arm is deleted: it was unreachable once `topic_text` folds a missing body into `None`. `box_points_to_box_help` is replaced by `box_prints_the_text_get_guide_serves` (exit 0, equals `GetGuide::topic_text("box")`, not a refusal). `#[derive(Debug)]` now follows the doc comment on `Outcome`. New `tests/cli_guide.rs` runs the built binary: context-miner exits 0 and starts `# Context miner`; box exits 0 and is no refusal; `nope` exits 2 with `NOT SHOWN — unknown guide topic 'nope'`; `librarian` (registered, non-public) exits 2.

Evidence:
- `scripts/with-slot.sh cargo test --lib cli::guide`: 4 passed.
- `scripts/with-slot.sh cargo test --test cli_guide`: 4 passed.
- `scripts/with-slot.sh cargo test --lib tools::guide`: 82 passed (tools::guide, guide_ledger, guide_rearm), 0 failed.
- `cargo clippy --all-targets -- -D warnings`: clean. `./bundled/fmt-mine.sh --check`: clean (rc 0).
- Mutation: with `if out.code != 0 {` changed to `if false && out.code != 0 {` in `run`, `cargo test --test cli_guide` gave 2 FAILED (the `nope` and `librarian` exit-2 tests), 2 passed. Reverted; the file is byte-identical to the committed one.
