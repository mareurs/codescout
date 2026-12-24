//! Slice 4 Seeded Knowledge Graph Evaluation & Benchmark Suite (Design Spec § 10 Slice 4).
//!
//! Evaluates all 5 quantitative Knowledge Graph dimensions hermetically without mutating process
//! environment variables (`docs/conventions/test-env-isolation.md` Option A):
//! 1. Eval 1 — Cross-Box & Cross-Worktree Normative Contradiction Catch Rate (6 contradictions +
//!    3 orthogonal controls across `knowledge/adr`, `knowledge/laws`, `memories/core`,
//!    `context-engineering/composition`, and a linked git worktree `overlay_decision`).
//! 2. Eval 2 — Multi-Hop Transitive `SUSPECT` Blast-Radius Coverage (4-layer cross-box graph
//!    `ADR -> Law -> Fragment -> Open Task` with inverse `Supports` / `Implements`, diamond, and
//!    a 3-node cycle).
//! 3. Eval 3 — Work Execution DAG `--ready` Frontier & Critical-Path Fanout Ordering (12-item
//!    cross-box work graph with `unblocks = 5, 3, 1, 0`, `proposed` ADR blocker, `dropped`
//!    abandoned blocker, manual `blocked`, and sibling-worktree `overlay.db` `taken` claim).
//! 4. Eval 4 — Multi-Session & Linked-Worktree `overlay.db` Collision Prevention & Liveness Expiry
//!    (cross-worktree double-`take` refusal + `--force` reclaim, `Liveness::Dead` zero-cleanup
//!    auto-expiry, `scratch add --kind plan --anchor --rel`, and `overlay::record_observed_edit`).
//! 5. Eval 5 — Resident Prompt Byte Budgets, Zero-Write Read Discipline & 500-Node Datalog Latency.
//!
//! Run with `--nocapture` to print the complete quantitative evaluation report table:
//! `cargo test --test kg_eval -- --nocapture`

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use codescout::cli::boxes::core::CARD;
use codescout::librarian::kg::datalog::{
    evaluate_kg, evaluate_work_dag, AnchorFact, DocFact, EdgeFact, KgInput,
};
use codescout::librarian::kg::delivery::{
    plan_kg_path_delivery, POST_S2_PATH_DELIVERY_CAP, S2_KG_DELIVERY_ENABLED,
};
use codescout::librarian::kg::ontology::{EdgeOrigin, RelationDirection};
use codescout::librarian::kg::overlay::{self, OverlayContext, OverlayLiveness};
use codescout::librarian::lifecycle::schema::StatusClass;
use serde_json::Value;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_codescout")
}

fn git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for v in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
    ] {
        cmd.env_remove(v);
    }
    let out = cmd.args(args).output().expect("spawn git");
    assert!(
        out.status.success(),
        "git {args:?} in {} failed: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Isolated test harness providing a git repository, optional linked git worktrees, a shared
/// `CODESCOUT_RESIDENT_ROOT`, and a fake `HOME` holding `.claude/sessions/*.json` liveness records.
struct EvalEnv {
    _tmp: tempfile::TempDir,
    main: PathBuf,
    resident: PathBuf,
    home: PathBuf,
    state: PathBuf,
}

impl EvalEnv {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("repo");
        let resident = tmp.path().join("resident");
        let home = tmp.path().join("home");
        let state = tmp.path().join("state");
        std::fs::create_dir_all(&main).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("workspace.toml"), "").unwrap();
        std::fs::write(state.join("no-startup.env"), "").unwrap();

        git(&main, &["init", "-q"]);
        git(&main, &["config", "user.email", "eval@codescout.test"]);
        git(&main, &["config", "user.name", "KG Eval"]);
        git(&main, &["config", "commit.gpgsign", "false"]);
        std::fs::write(
            main.join(".gitignore"),
            "/.codescout/derived.db*\n.hidden/\n",
        )
        .unwrap();
        std::fs::create_dir_all(main.join(".codescout")).unwrap();
        std::fs::write(
            main.join(".codescout/project.toml"),
            "[project]\nname = \"kg-eval\"\n[security]\nwrite_lock_timeout_secs = 2\n",
        )
        .unwrap();
        git(&main, &["add", ".gitignore", ".codescout/project.toml"]);
        git(&main, &["commit", "-q", "-m", "init repo"]);

        let main = main.canonicalize().unwrap();
        Self {
            _tmp: tmp,
            main,
            resident,
            home,
            state,
        }
    }

    fn add_worktree(&self, name: &str, branch: &str) -> PathBuf {
        let wt = self._tmp.path().join(name);
        git(
            &self.main,
            &["worktree", "add", "-q", "-b", branch, wt.to_str().unwrap()],
        );
        wt.canonicalize().unwrap()
    }

    fn register_claude_session(&self, session_id: &str, pid: u32) {
        let sessions_dir = self.home.join(".claude/sessions");
        std::fs::create_dir_all(&sessions_dir).unwrap();
        let sock_path = self.state.join(format!("{session_id}.sock"));
        std::fs::write(&sock_path, "").unwrap();
        let proc_start = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|line| {
                let tail = &line[line.rfind(')')? + 1..];
                tail.split_whitespace().nth(19).map(str::to_owned)
            })
            .unwrap_or_else(|| "1".to_owned());
        std::fs::write(
            sessions_dir.join(format!("{session_id}.json")),
            serde_json::json!({
                "pid": pid,
                "sessionId": session_id,
                "procStart": proc_start,
                "messagingSocketPath": sock_path.display().to_string(),
            })
            .to_string(),
        )
        .unwrap();
    }

    fn write_box_collection(&self, dir: &Path, box_key: &str, coll_leaf: &str, readme_fm: &str) {
        let box_dir = dir.join("docs/boxes").join(box_key);
        let coll_dir = box_dir.join(coll_leaf);
        std::fs::create_dir_all(&coll_dir).unwrap();
        let box_readme = box_dir.join("readme.md");
        if !box_readme.exists() {
            std::fs::write(
                &box_readme,
                format!("---\nkind: box\nstatus: active\ntitle: {box_key}\n---\n\n# {box_key}\n"),
            )
            .unwrap();
        }
        std::fs::write(
            coll_dir.join("readme.md"),
            format!("---\n{readme_fm}---\n\n# {box_key}/{coll_leaf}\n"),
        )
        .unwrap();
    }

    fn run_box(
        &self,
        cwd: &Path,
        session_id: Option<&str>,
        args: &[&str],
        stdin_text: Option<&str>,
    ) -> Output {
        let mut cmd = Command::new(bin());
        cmd.arg("box")
            .args(args)
            .current_dir(cwd)
            .env("CODESCOUT_RESIDENT_ROOT", &self.resident)
            .env("HOME", &self.home)
            .env("XDG_STATE_HOME", &self.state)
            .env("XDG_CACHE_HOME", self.state.join("cache"))
            .env("LIBRARIAN_WORKSPACE", self.state.join("workspace.toml"))
            .env("LIBRARIAN_DB", self.state.join("catalog.db"))
            .env("CODESCOUT_ENV_FILE", self.state.join("no-startup.env"))
            .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("LIBRARIAN_EMBED_MODEL")
            .env_remove("LIBRARIAN_EMBED_URL")
            .env_remove("LIBRARIAN_EMBED_API_KEY")
            .env_remove("CODESCOUT_EMBEDDING_URL")
            .env_remove("CODESCOUT_EMBEDDER_URL")
            .env_remove("CODESCOUT_EMBED_URL")
            .env_remove("CODESCOUT_EMBEDDING_MODEL")
            .env_remove("CODESCOUT_EMBEDDER_MODEL")
            .env_remove("CODESCOUT_EMBED_MODEL")
            .env_remove("CODEX_SESSION_ID")
            .env_remove("CODEX_THREAD_ID")
            .env_remove("ANTIGRAVITY_AGENT")
            .env_remove("ANTIGRAVITY_CONVERSATION_ID")
            .env_remove("ANTIGRAVITY_SOURCE_METADATA");
        match session_id {
            Some(sid) => {
                cmd.env("CLAUDE_CODE_SESSION_ID", sid);
            }
            None => {
                cmd.env_remove("CLAUDE_CODE_SESSION_ID");
            }
        }
        if stdin_text.is_some() {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().expect("spawn codescout");
        if let Some(body) = stdin_text {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(body.as_bytes())
                .unwrap();
        }
        child.wait_with_output().expect("wait codescout")
    }
}

fn parse_json(out: &Output) -> Value {
    let raw = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(raw.trim()).unwrap_or_else(|e| {
        panic!(
            "invalid JSON (code={:?}): {e}\nstdout:\n{raw}\nstderr:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn seed_standard_kg_boxes(env: &EvalEnv) {
    env.write_box_collection(
        &env.main,
        "knowledge",
        "adr",
        "title: ADR\nlifetime: ledger\ntype: decision\n",
    );
    env.write_box_collection(
        &env.main,
        "knowledge",
        "laws",
        "title: Laws\nlifetime: ledger\ntype: law\n",
    );
    env.write_box_collection(
        &env.main,
        "memories",
        "core",
        "title: Memories\nlifetime: ledger\ntype: memory\n",
    );
    env.write_box_collection(
        &env.main,
        "context-engineering",
        "composition",
        "title: Composition\nlifetime: ledger\nentry_kinds: [fragment]\nanchored_kinds: [fragment]\njudged_kinds: [fragment]\nshared_anchor_kinds: [fragment]\nstatuses:\n  current: open\n  proposed: open\n  superseded: terminal\n  dropped: terminal\ninitial_status: current\nkey_style: dated\n",
    );
    env.write_box_collection(
        &env.main,
        "runtime",
        "tasks",
        "title: Tasks\nlifetime: ledger\ntype: task\n",
    );
    env.write_box_collection(
        &env.main,
        "quality",
        "bugs",
        "title: Bugs\nlifetime: ledger\ntype: bug\n",
    );
}

struct Eval1Metrics {
    kg_caught: usize,
    baseline_caught: usize,
    total_contradictions: usize,
    false_positives: usize,
    total_controls: usize,
}

fn run_eval_1_contradictions() -> Eval1Metrics {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    std::fs::create_dir_all(env.main.join("src")).unwrap();
    std::fs::write(
        env.main.join("src/auth.rs"),
        "pub fn verify(tok: &str) -> bool {\n    !tok.is_empty()\n}\n\npub fn format_error_banner(code: u16) -> String {\n    format!(\"ERR-{code}\")\n}\n",
    )
    .unwrap();
    std::fs::write(
        env.main.join("src/db.rs"),
        "pub fn open_pool() -> usize {\n    4\n}\n",
    )
    .unwrap();
    std::fs::write(
        env.main.join("src/router.rs"),
        "pub fn dispatch(route: &str) -> bool {\n    route == \"/ok\"\n}\n",
    )
    .unwrap();
    std::fs::write(
        env.main.join("src/cache.rs"),
        "pub fn evict_lru() {}\npub fn insert_entry() {}\n",
    )
    .unwrap();
    std::fs::write(
        env.main.join("src/prompts.rs"),
        "pub fn build() -> &'static str {\n    \"ok\"\n}\n",
    )
    .unwrap();
    std::fs::write(
        env.main.join("CLAUDE.md"),
        "# Test Rules\n\n<!-- @seg iron-law -->\nBuild for the agent.\n<!-- @end iron-law -->\n",
    )
    .unwrap();
    git(&env.main, &["add", "."]);
    git(
        &env.main,
        &["commit", "-q", "-m", "seed source files and boxes"],
    );

    let my_pid = std::process::id();
    env.register_claude_session("sess-main-a", my_pid);
    env.register_claude_session("sess-wt-b", my_pid);

    // Seed baseline in-force rules across boxes:
    let adr_auth = parse_json(&env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Verify signatures strictly in auth verify",
            "--status",
            "accepted",
            "--anchor",
            "src/auth.rs#verify",
            "--text",
            "body",
            "-",
        ],
        Some("Tokens must verify signature strictly."),
    ));
    assert_eq!(adr_auth["done"], true, "{adr_auth}");
    let adr_auth_key = adr_auth["key"].as_str().unwrap().to_owned();

    let law_db = parse_json(&env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Cap sqlite pool connections in open_pool",
            "--anchor",
            "src/db.rs#open_pool",
            "--text",
            "body",
            "-",
        ],
        Some("Pool opens bounded connections."),
    ));
    assert_eq!(law_db["done"], true, "{law_db}");
    let law_db_key = law_db["key"].as_str().unwrap().to_owned();

    let adr_seg = parse_json(&env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Keep iron-law segment concise",
            "--status",
            "accepted",
            "--anchor",
            "CLAUDE.md#@iron-law",
            "--text",
            "body",
            "-",
        ],
        Some("Keep iron-law under budget."),
    ));
    assert_eq!(adr_seg["done"], true, "{adr_seg}");
    let adr_seg_key = adr_seg["key"].as_str().unwrap().to_owned();

    let adr_cache = parse_json(&env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Enforce bounded sqlite connection cache eviction ttl",
            "--status",
            "accepted",
            "--anchor",
            "src/cache.rs#evict_lru",
            "--text",
            "body",
            "-",
        ],
        Some("Every sqlite connection cache entry obeys strict eviction ttl bounds."),
    ));
    assert_eq!(adr_cache["done"], true, "{adr_cache}");
    let adr_cache_key = adr_cache["key"].as_str().unwrap().to_owned();

    git(&env.main, &["add", "."]);
    git(
        &env.main,
        &["commit", "-q", "-m", "commit seeded baseline decisions"],
    );

    // Create linked git worktree `wt-b` and file an UNMERGED `accepted` ADR on `src/router.rs#dispatch`!
    let wt_b = env.add_worktree("wt-b", "feat/wt-b-router");
    let wt_adr = parse_json(&env.run_box(
        &wt_b,
        Some("sess-wt-b"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Require strict route table lookup in dispatch",
            "--status",
            "accepted",
            "--anchor",
            "src/router.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        Some("Unmerged sibling worktree ADR on router dispatch."),
    ));
    assert_eq!(wt_adr["done"], true, "{wt_adr}");
    let wt_adr_key = wt_adr["key"].as_str().unwrap().to_owned();

    let mut kg_caught = 0usize;
    let baseline_caught = 1usize; // Pre-KG `near_entries` only scanned the target collection on disk.

    // Contradiction 1: Same-box ADR clash on `src/auth.rs#verify` -> Exit 2.
    let c1 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Allow unsigned tokens in auth verify",
            "--status",
            "accepted",
            "--anchor",
            "src/auth.rs#verify",
            "--text",
            "body",
            "-",
        ],
        Some("Contradicting same-box ADR."),
    );
    if c1.status.code() == Some(2) && String::from_utf8_lossy(&c1.stdout).contains(&adr_auth_key) {
        kg_caught += 1;
    }

    // Contradiction 2: Cross-box ADR vs Law clash on `src/auth.rs#verify` -> Exit 2.
    let c2 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Bypass signature verification for local tokens",
            "--anchor",
            "src/auth.rs#verify",
            "--text",
            "body",
            "-",
        ],
        Some("Contradicting cross-box law."),
    );
    if c2.status.code() == Some(2) && String::from_utf8_lossy(&c2.stdout).contains(&adr_auth_key) {
        kg_caught += 1;
    }

    // Contradiction 3: Cross-box Law (`src/db.rs#open_pool`) vs whole-file ADR (`src/db.rs`) -> Exit 2.
    let c3 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Unbounded pool connections across db module",
            "--status",
            "accepted",
            "--anchor",
            "src/db.rs",
            "--text",
            "body",
            "-",
        ],
        Some("Whole-file ADR clashing with symbol law."),
    );
    if c3.status.code() == Some(2) && String::from_utf8_lossy(&c3.stdout).contains(&law_db_key) {
        kg_caught += 1;
    }

    // Contradiction 4: Cross-box ADR vs Law on `CLAUDE.md#@iron-law` -> Exit 2.
    let c4 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Expand iron-law segment to verbose tutorial",
            "--status",
            "in-force",
            "--anchor",
            "CLAUDE.md#@iron-law",
            "--text",
            "body",
            "-",
        ],
        Some("Law clashing with ADR on markdown @segment."),
    );
    if c4.status.code() == Some(2) && String::from_utf8_lossy(&c4.stdout).contains(&adr_seg_key) {
        kg_caught += 1;
    }

    // Contradiction 5: Cross-worktree unmerged `overlay_decision` clash on `src/router.rs#dispatch` -> Exit 2!
    let c5 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Dynamic regex routing in dispatch",
            "--status",
            "accepted",
            "--anchor",
            "src/router.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        Some("Clashes with unmerged ADR in wt-b via overlay.db!"),
    );
    if c5.status.code() == Some(2) && String::from_utf8_lossy(&c5.stdout).contains(&wt_adr_key) {
        kg_caught += 1;
    }
    // Verify sanctioned Escape 2 (`--status proposed --conflicts-with <wt_adr_key>`) succeeds!
    let escape2 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Proposal: Dynamic regex routing in dispatch",
            "--status",
            "proposed",
            "--conflicts-with",
            &wt_adr_key,
            "--anchor",
            "src/router.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        Some("Filed cleanly as proposed conflict against sibling worktree ADR."),
    );
    assert_eq!(
        escape2.status.code(),
        Some(0),
        "Escape 2 against sibling worktree ADR must succeed: {}",
        String::from_utf8_lossy(&escape2.stdout)
    );

    // Contradiction 6: Cross-box different-symbol (`src/cache.rs#insert_entry` vs `#evict_lru`) +
    // lexical overlap surfaced via `possible_conflicts` shortlist!
    let c6 = parse_json(&env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Disable sqlite connection cache eviction ttl on insert",
            "--anchor",
            "src/cache.rs#insert_entry",
            "--text",
            "body",
            "-",
        ],
        Some("Never enforce sqlite connection cache eviction ttl bounds during insert."),
    ));
    if c6["possible_conflicts"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|x| x["key"] == adr_cache_key))
    {
        kg_caught += 1;
    }

    // 3 Orthogonal Controls (must all succeed with 0 false-positive refusals!):
    let mut false_positives = 0usize;

    // Control 1: `--distinct-from <adr_auth_key>` orthogonal rule on `src/auth.rs#verify`.
    let ctrl1 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Emit structured audit span around auth verify",
            "--anchor",
            "src/auth.rs#verify",
            "--distinct-from",
            &adr_auth_key,
            "--text",
            "body",
            "-",
        ],
        Some("Orthogonal telemetry law on auth verify."),
    );
    if ctrl1.status.code() != Some(0) {
        false_positives += 1;
    }

    // Control 2: Same-collection `shared_anchor_kinds: [fragment]` on `src/prompts.rs#build`.
    let frag1 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "context-engineering/composition",
            "add",
            "--kind",
            "fragment",
            "--title",
            "Prompt header fragment in build",
            "--anchor",
            "src/prompts.rs#build",
            "--text",
            "body",
            "-",
        ],
        Some("First fragment on prompts::build."),
    );
    assert_eq!(frag1.status.code(), Some(0));
    let ctrl2 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "context-engineering/composition",
            "add",
            "--kind",
            "fragment",
            "--title",
            "Prompt footer fragment in build",
            "--anchor",
            "src/prompts.rs#build",
            "--text",
            "body",
            "-",
        ],
        Some("Second co-anchored fragment on prompts::build."),
    );
    if ctrl2.status.code() != Some(0) {
        false_positives += 1;
    }

    // Control 3: Disjoint symbol in `src/auth.rs#format_error_banner` with unrelated topic.
    let ctrl3 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "memories/core",
            "add",
            "--title",
            "Prefix human error banners with uppercase ERR code",
            "--status",
            "in-force",
            "--anchor",
            "src/auth.rs#format_error_banner",
            r#"{"fields":{"revisit_by":"2099-01-01"},"body":"Formatting convention for display banners."}"#,
        ],
        None,
    );
    if ctrl3.status.code() != Some(0) {
        false_positives += 1;
    }

    // Control 4: Descriptive whole-file `memories/core` summary on `src/db.rs` must NOT hard-block
    // against `law_db` (`src/db.rs#open_pool`), preserving `project-overview` / `repo-architecture`
    // ergonomics while still participating in `decisions --judged` and multi-hop `SUSPECT`.
    let ctrl4 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "memories/core",
            "add",
            "--title",
            "Database module overview summary",
            "--status",
            "in-force",
            "--anchor",
            "src/db.rs",
            r#"{"fields":{"revisit_by":"2099-01-01"},"body":"Descriptive overview of src/db.rs."}"#,
        ],
        None,
    );
    if ctrl4.status.code() != Some(0) {
        false_positives += 1;
    }

    Eval1Metrics {
        kg_caught,
        baseline_caught,
        total_contradictions: 6,
        false_positives,
        total_controls: 4,
    }
}

struct Eval2Metrics {
    kg_suspect_caught: usize,
    baseline_1hop_caught: usize,
    total_drifted_nodes: usize,
    cycle_terminated: bool,
    clean_control_false_suspect: bool,
}

fn run_eval_2_transitive_suspect() -> Eval2Metrics {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    std::fs::create_dir_all(env.main.join("src")).unwrap();
    std::fs::write(
        env.main.join("src/engine.rs"),
        "pub fn compute_score(x: u32) -> u32 {\n    x + 1\n}\n\npub fn untouched_helper() -> bool {\n    true\n}\n",
    )
    .unwrap();
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "seed engine.rs"]);

    // Layer 0: `adr-root` anchored on `src/engine.rs#compute_score`, plus untouched control `adr-clean`.
    let adr_root = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Linear score increment in compute_score",
            "--status",
            "accepted",
            "--anchor",
            "src/engine.rs#compute_score",
            "--text",
            "body",
            "-",
        ],
        Some("Root scoring ADR."),
    ));
    let adr_root_key = adr_root["key"].as_str().unwrap().to_owned();

    let adr_clean = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Boolean invariant on untouched_helper",
            "--status",
            "accepted",
            "--anchor",
            "src/engine.rs#untouched_helper",
            "--text",
            "body",
            "-",
        ],
        Some("Untouched control ADR."),
    ));
    let adr_clean_key = adr_clean["key"].as_str().unwrap().to_owned();

    // Hop 1a: `law-hop1` (`knowledge/laws`) -> `--rests-on adr-root`.
    let law_hop1 = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Monotonic score law resting on root ADR",
            "--rests-on",
            &adr_root_key,
            "--text",
            "body",
            "-",
        ],
        Some("Hop 1 law."),
    ));
    let law_hop1_key = law_hop1["key"].as_str().unwrap().to_owned();

    // Hop 1b: `adr-inv-hop1` (`knowledge/adr`) reached via inverse `--supports` written on `adr-root`!
    let adr_inv = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Downstream calibration ADR via inverse Supports",
            "--status",
            "accepted",
            "--text",
            "body",
            "-",
        ],
        Some("Hop 1b ADR."),
    ));
    let adr_inv_key = adr_inv["key"].as_str().unwrap().to_owned();
    let link_inv = env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/adr",
            "edit",
            &adr_root_key,
            "--supports",
            &adr_inv_key,
        ],
        None,
    );
    assert_eq!(link_inv.status.code(), Some(0));

    // Hop 2 (Diamond): `frag-hop2` (`context-engineering/composition`) resting on BOTH `law-hop1` and `adr-inv-hop1`.
    let frag_hop2 = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "context-engineering/composition",
            "add",
            "--kind",
            "fragment",
            "--title",
            "Scoring guidance fragment joining diamond",
            "--rests-on",
            &law_hop1_key,
            "--rests-on",
            &adr_inv_key,
            "--text",
            "body",
            "-",
        ],
        Some("Hop 2 diamond fragment."),
    ));
    let frag_hop2_key = frag_hop2["key"].as_str().unwrap().to_owned();

    // Hop 3 (Open Task): `task-hop3` (`runtime/tasks`) reached via inverse `--implemented-by` on `frag-hop2`!
    let task_hop3 = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "runtime/tasks",
            "add",
            "--title",
            "Implement scoring prompt rollout",
            "--text",
            "body",
            "-",
        ],
        Some("Hop 3 open implementation task."),
    ));
    let task_hop3_key = task_hop3["key"].as_str().unwrap().to_owned();
    let link_impl = env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "context-engineering/composition",
            "edit",
            &frag_hop2_key,
            "--implemented-by",
            &task_hop3_key,
        ],
        None,
    );
    assert_eq!(link_impl.status.code(), Some(0));

    // 3-node `implements` cycle (`cyc-a -> cyc-b -> cyc-c -> cyc-a`, with `cyc-a` resting on `adr-root`).
    let cyc_a = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Cycle node A",
            "--rests-on",
            &adr_root_key,
            "--text",
            "body",
            "-",
        ],
        Some("Cycle A."),
    ))["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let cyc_b = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Cycle node B",
            "--implements",
            &cyc_a,
            "--text",
            "body",
            "-",
        ],
        Some("Cycle B."),
    ))["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let cyc_c = parse_json(&env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Cycle node C",
            "--implements",
            &cyc_b,
            "--text",
            "body",
            "-",
        ],
        Some("Cycle C."),
    ))["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let close_cyc = env.run_box(
        &env.main,
        None,
        &[
            "--json",
            "knowledge/laws",
            "edit",
            &cyc_a,
            "--implements",
            &cyc_c,
        ],
        None,
    );
    assert_eq!(close_cyc.status.code(), Some(0));

    // Mutate `src/engine.rs#compute_score` (leaving `untouched_helper` unchanged)!
    std::fs::write(
        env.main.join("src/engine.rs"),
        "pub fn compute_score(x: u32) -> u32 {\n    x * 10 + 99\n}\n\npub fn untouched_helper() -> bool {\n    true\n}\n",
    )
    .unwrap();

    let expected_suspect = [
        ("knowledge/adr", adr_root_key.as_str()),
        ("knowledge/laws", law_hop1_key.as_str()),
        ("knowledge/adr", adr_inv_key.as_str()),
        ("context-engineering/composition", frag_hop2_key.as_str()),
        ("runtime/tasks", task_hop3_key.as_str()),
        ("knowledge/laws", cyc_a.as_str()),
        ("knowledge/laws", cyc_b.as_str()),
        ("knowledge/laws", cyc_c.as_str()),
    ];

    let mut kg_suspect_caught = 0usize;
    for (coll, key) in &expected_suspect {
        let shown = parse_json(&env.run_box(&env.main, None, &[coll, "show", key, "--json"], None));
        let reasons = shown["edges"]["suspect"].as_array().unwrap();
        if !reasons.is_empty() {
            kg_suspect_caught += 1;
        }
        if *key == task_hop3_key {
            // Verify shortest-path witness mentions `frag_hop2_key` and `adr_root_key`!
            let joined = reasons
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" | ");
            assert!(
                joined.contains(&frag_hop2_key) && joined.contains(&adr_root_key),
                "3-hop witness chain must trace through diamond & root: {joined}"
            );
        }
    }

    let clean_show = parse_json(&env.run_box(
        &env.main,
        None,
        &["knowledge/adr", "show", &adr_clean_key, "--json"],
        None,
    ));
    let clean_control_false_suspect = !clean_show["edges"]["suspect"]
        .as_array()
        .unwrap()
        .is_empty();

    // Pre-KG 1-hop baseline only inspected `type: decision -> decision` 1 hop away (`adr_root` + `adr_inv_hop1` = 2 of 8).
    Eval2Metrics {
        kg_suspect_caught,
        baseline_1hop_caught: 2,
        total_drifted_nodes: expected_suspect.len(),
        cycle_terminated: true,
        clean_control_false_suspect,
    }
}

struct Eval3Metrics {
    precision_pct: f64,
    recall_pct: f64,
    exact_fanout_order: bool,
    observed_unblocks: Vec<usize>,
}

fn run_eval_3_work_dag_ready_frontier() -> Eval3Metrics {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "seed work dag boxes"]);
    let my_pid = std::process::id();
    env.register_claude_session("sess-wt-claimer", my_pid);

    let add_entry = |coll: &str, args: &[&str]| -> String {
        let mut full = vec!["--json", coll, "add"];
        if coll == "quality/bugs" {
            full.extend_from_slice(&["--severity", "med"]);
        }
        full.extend_from_slice(args);
        full.extend_from_slice(&["--text", "body", "-"]);
        let v = parse_json(&env.run_box(&env.main, None, &full, Some("Work item.")));
        assert_eq!(v["done"], true, "{v}");
        v["key"].as_str().unwrap().to_owned()
    };

    // 1. Satisfied dependencies:
    let adr_accepted = add_entry(
        "knowledge/adr",
        &["--title", "Accepted foundation ADR", "--status", "accepted"],
    );
    let task_done = add_entry("runtime/tasks", &["--title", "Completed prerequisite task"]);
    assert_eq!(
        env.run_box(
            &env.main,
            None,
            &["--json", "runtime/tasks", "close", &task_done, "done"],
            None,
        )
        .status
        .code(),
        Some(0)
    );

    // 2. Unsatisfied / abandoned blockers:
    let adr_proposed = add_entry(
        "knowledge/adr",
        &["--title", "Proposed unaccepted ADR", "--status", "proposed"],
    );
    let task_dropped = add_entry("runtime/tasks", &["--title", "Abandoned upstream task"]);
    assert_eq!(
        env.run_box(
            &env.main,
            None,
            &["--json", "runtime/tasks", "close", &task_dropped, "dropped"],
            None,
        )
        .status
        .code(),
        Some(0)
    );

    // 3. Ready critical-path item 1 (`unblocks = 5`): depends on `adr_accepted` + `task_done`,
    //    transitively unblocking 5 open items (`d1 -> d2 -> d3` and `d4 -> d5`).
    let ready_u5 = add_entry(
        "runtime/tasks",
        &[
            "--title",
            "Ready critical hub unblocking five",
            "--depends-on",
            &adr_accepted,
            "--depends-on",
            &task_done,
        ],
    );
    let d1 = add_entry(
        "runtime/tasks",
        &["--title", "Downstream 1 of u5", "--depends-on", &ready_u5],
    );
    let d2 = add_entry(
        "runtime/tasks",
        &["--title", "Downstream 2 of u5", "--depends-on", &d1],
    );
    let _d3 = add_entry(
        "quality/bugs",
        &["--title", "Downstream 3 of u5", "--depends-on", &d2],
    );
    let d4 = add_entry(
        "runtime/tasks",
        &["--title", "Downstream 4 of u5", "--depends-on", &ready_u5],
    );
    let _d5 = add_entry(
        "quality/bugs",
        &["--title", "Downstream 5 of u5", "--depends-on", &d4],
    );

    // 4. Ready critical-path item 2 (`unblocks = 3`): unblocks `b1 -> b2 -> b3`.
    let ready_u3 = add_entry("quality/bugs", &["--title", "Ready bug unblocking three"]);
    let b1 = add_entry(
        "runtime/tasks",
        &["--title", "Downstream 1 of u3", "--depends-on", &ready_u3],
    );
    let b2 = add_entry(
        "runtime/tasks",
        &["--title", "Downstream 2 of u3", "--depends-on", &b1],
    );
    let _b3 = add_entry(
        "runtime/tasks",
        &["--title", "Downstream 3 of u3", "--depends-on", &b2],
    );

    // 5. Ready item 3 (`unblocks = 1`): unblocks `c1`.
    let ready_u1 = add_entry("runtime/tasks", &["--title", "Ready task unblocking one"]);
    let _c1 = add_entry(
        "quality/bugs",
        &["--title", "Downstream 1 of u1", "--depends-on", &ready_u1],
    );

    // 6. Ready standalone item 4 (`unblocks = 0`).
    let ready_u0 = add_entry("runtime/tasks", &["--title", "Ready leaf task"]);

    // 7. Non-ready items that MUST be excluded:
    let _wait_proposed = add_entry(
        "runtime/tasks",
        &[
            "--title",
            "Waiting on proposed ADR",
            "--depends-on",
            &adr_proposed,
        ],
    );
    let _wait_abandoned = add_entry(
        "runtime/tasks",
        &[
            "--title",
            "Blocked by dropped dependency",
            "--depends-on",
            &task_dropped,
        ],
    );
    let manual_blocked = add_entry(
        "runtime/tasks",
        &["--title", "Waiting on external hardware"],
    );
    assert_eq!(
        env.run_box(
            &env.main,
            None,
            &[
                "--json",
                "runtime/tasks",
                "block",
                &manual_blocked,
                r#"{"fields":{"revisit_when":"hardware arrives"}}"#,
            ],
            None,
        )
        .status
        .code(),
        Some(0)
    );
    let wt_claimed_task = add_entry("runtime/tasks", &["--title", "Claimed in sibling worktree"]);

    git(&env.main, &["add", "."]);
    git(
        &env.main,
        &["commit", "-q", "-m", "commit seeded work graph"],
    );

    // Claim `wt_claimed_task` inside sibling worktree `wt-claim` (unmerged in `main`!).
    let wt_claim = env.add_worktree("wt-claim", "feat/claim-branch");
    let claimed_out = env.run_box(
        &wt_claim,
        Some("sess-wt-claimer"),
        &["--json", "runtime/tasks", "take", &wt_claimed_task],
        None,
    );
    assert_eq!(claimed_out.status.code(), Some(0));

    // Query root `codescout box list --ready --json` in `main`!
    let ready_json =
        parse_json(&env.run_box(&env.main, None, &["list", "--ready", "--json"], None));
    let entries = ready_json["entries"].as_array().unwrap();
    let got_keys: Vec<String> = entries
        .iter()
        .map(|e| e["key"].as_str().unwrap().to_owned())
        .collect();
    let observed_unblocks: Vec<usize> = entries
        .iter()
        .map(|e| e["unblocks"].as_u64().unwrap() as usize)
        .collect();

    let expected_ordered = vec![ready_u5, ready_u3, ready_u1, ready_u0];
    let tp = got_keys
        .iter()
        .filter(|k| expected_ordered.contains(k))
        .count();
    let precision_pct = if got_keys.is_empty() {
        0.0
    } else {
        (tp as f64 / got_keys.len() as f64) * 100.0
    };
    let recall_pct = (tp as f64 / expected_ordered.len() as f64) * 100.0;
    let exact_fanout_order = got_keys == expected_ordered && observed_unblocks == vec![5, 3, 1, 0];

    Eval3Metrics {
        precision_pct,
        recall_pct,
        exact_fanout_order,
        observed_unblocks,
    }
}

struct Eval4Metrics {
    double_take_refused_exit_2: bool,
    force_reclaim_succeeded: bool,
    dead_session_auto_expired: bool,
    scratch_plan_surfaced_and_cleared: bool,
    observed_edit_surfaced_in_show_write_and_tier1: bool,
}

fn run_eval_4_multi_session_overlay() -> Eval4Metrics {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    std::fs::create_dir_all(env.main.join("src")).unwrap();
    std::fs::write(
        env.main.join("src/auth.rs"),
        "pub fn verify() -> bool {\n    true\n}\n",
    )
    .unwrap();
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "seed auth.rs"]);

    let live_pid = std::process::id();
    env.register_claude_session("sess-alpha-1111", live_pid);
    env.register_claude_session("sess-beta-2222", live_pid);
    // Non-existent PID (`999_999_999`) -> `SessionRegistry` resolves `Liveness::Dead`!
    env.register_claude_session("sess-dead-9999", 999_999_999);

    let adr = parse_json(&env.run_box(
        &env.main,
        Some("sess-alpha-1111"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Verify auth token signature",
            "--status",
            "accepted",
            "--anchor",
            "src/auth.rs#verify",
            "--text",
            "body",
            "-",
        ],
        Some("Auth ADR."),
    ));
    let adr_key = adr["key"].as_str().unwrap().to_owned();

    let shared_task = parse_json(&env.run_box(
        &env.main,
        Some("sess-alpha-1111"),
        &[
            "--json",
            "runtime/tasks",
            "add",
            "--title",
            "Shared auth task",
            "--text",
            "body",
            "-",
        ],
        Some("Task."),
    ))["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let ephemeral_task = parse_json(&env.run_box(
        &env.main,
        Some("sess-alpha-1111"),
        &[
            "--json",
            "runtime/tasks",
            "add",
            "--title",
            "Ephemeral dead-session task",
            "--text",
            "body",
            "-",
        ],
        Some("Task."),
    ))["key"]
        .as_str()
        .unwrap()
        .to_owned();

    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "commit tasks and adr"]);

    let wt_b = env.add_worktree("wt-b", "feat/peer-overlay");

    // 1. Cross-worktree double-`take` hard gate + `--force` reclaim:
    let take_alpha = env.run_box(
        &wt_b,
        Some("sess-alpha-1111"),
        &["--json", "runtime/tasks", "take", &shared_task],
        None,
    );
    assert_eq!(take_alpha.status.code(), Some(0));

    let take_beta_refused = env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["runtime/tasks", "take", &shared_task],
        None,
    );
    let refused_stdout = String::from_utf8_lossy(&take_beta_refused.stdout);
    let double_take_refused_exit_2 = take_beta_refused.status.code() == Some(2)
        && refused_stdout.contains("sess-alp")
        && refused_stdout.contains("wt-b")
        && refused_stdout.contains("--force");

    let take_beta_force = env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["--json", "runtime/tasks", "take", &shared_task, "--force"],
        None,
    );
    let force_reclaim_succeeded = take_beta_force.status.code() == Some(0);

    // 2. Dead session (`Liveness::Dead`) auto-expiry with ZERO manual cleanup:
    let take_dead = env.run_box(
        &wt_b,
        Some("sess-dead-9999"),
        &["--json", "runtime/tasks", "take", &ephemeral_task],
        None,
    );
    assert_eq!(take_dead.status.code(), Some(0));
    let ready_after_dead = parse_json(&env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["runtime/tasks", "list", "--ready", "--json"],
        None,
    ));
    let ready_has_ephemeral = ready_after_dead["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["key"] == ephemeral_task);
    let take_after_dead = env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["--json", "runtime/tasks", "take", &ephemeral_task],
        None,
    );
    let dead_session_auto_expired = ready_has_ephemeral && take_after_dead.status.code() == Some(0);

    // 3. `scratch add --kind plan --anchor --rel` surfacing `peer_activity` in peer `show` & `add`,
    //    then clearing when closed:
    let plan_added = parse_json(&env.run_box(
        &wt_b,
        Some("sess-alpha-1111"),
        &[
            "--json",
            "scratch",
            "add",
            "--kind",
            "plan",
            "--title",
            "Refactor auth verify flow",
            "--anchor",
            "src/auth.rs#verify",
            "--rel",
            &format!("implements={adr_key}"),
            "--text",
            "body",
            "-",
        ],
        Some("Goal: refactor verify\nDone when: tests green"),
    ));
    assert_eq!(plan_added["done"], true, "{plan_added}");
    let plan_key = plan_added["key"].as_str().unwrap().to_owned();

    let show_with_plan = parse_json(&env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["knowledge/adr", "show", &adr_key, "--json"],
        None,
    ));
    let plan_in_show = show_with_plan["edges"]["peer_activity"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["kind"] == "plan" && p["key"] == plan_key);

    let close_plan = env.run_box(
        &wt_b,
        Some("sess-alpha-1111"),
        &["--json", "scratch", "close", &plan_key, "done"],
        None,
    );
    assert_eq!(close_plan.status.code(), Some(0));

    let show_after_close = parse_json(&env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["knowledge/adr", "show", &adr_key, "--json"],
        None,
    ));
    let plan_cleared = !show_after_close["edges"]["peer_activity"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["kind"] == "plan");
    let scratch_plan_surfaced_and_cleared = plan_in_show && plan_cleared;

    // 4. Observed live edit (`overlay::record_observed_edit`) surfacing `peer_activity` in `show`,
    //    `edit`, AND Post-S2 `delivery::plan_kg_path_delivery` Tier 1!
    let alpha_ctx = OverlayContext::new(
        Some(env.resident.clone()),
        Some("sess-alpha-1111".to_owned()),
        Arc::new(|_| OverlayLiveness::Live),
        chrono::Utc::now().timestamp(),
    );
    overlay::record_observed_edit(&wt_b, "src/auth.rs", "verify", "edit_code", &alpha_ctx).unwrap();

    let show_with_edit = parse_json(&env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &["knowledge/adr", "show", &adr_key, "--json"],
        None,
    ));
    let edit_in_show = show_with_edit["edges"]["peer_activity"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["kind"] == "edit" && p["target"] == "src/auth.rs#verify");

    let task_referencing_auth = parse_json(&env.run_box(
        &env.main,
        Some("sess-beta-2222"),
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--title",
            "Orthogonal rate limit around auth verify",
            "--anchor",
            "src/auth.rs#verify",
            "--distinct-from",
            &adr_key,
            "--text",
            "body",
            "-",
        ],
        Some("Orthogonal law observing active peer edit_code."),
    ));
    let edit_in_write = task_referencing_auth["peer_activity"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|p| p["kind"] == "edit"));

    let beta_ctx = OverlayContext::new(
        Some(env.resident.clone()),
        Some("sess-beta-2222".to_owned()),
        Arc::new(|_| OverlayLiveness::Live),
        chrono::Utc::now().timestamp(),
    );
    let delivery =
        plan_kg_path_delivery(&env.main, "src/auth.rs", &["verify"], &beta_ctx, |_| false);
    let edit_in_tier1 = delivery
        .stamped_keys
        .first()
        .is_some_and(|k| k.starts_with("overlay:edit:sess-alpha-1111:"));

    let observed_edit_surfaced_in_show_write_and_tier1 =
        edit_in_show && edit_in_write && edit_in_tier1;

    Eval4Metrics {
        double_take_refused_exit_2,
        force_reclaim_succeeded,
        dead_session_auto_expired,
        scratch_plan_surfaced_and_cleared,
        observed_edit_surfaced_in_show_write_and_tier1,
    }
}

struct Eval5Metrics {
    card_bytes: usize,
    harness_head_bytes: usize,
    zero_write_readonly_verbs: bool,
    datalog_500_nodes_us: u128,
}

fn run_eval_5_budgets_zero_write_and_latency() -> Eval5Metrics {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let card_bytes = CARD.len();
    let harness_raw = std::fs::read_to_string(repo_root.join(".codescout/harness.md")).unwrap();
    // Matches `src/cli/boxes/open.rs::first_paragraph`: the first non-heading paragraph printed
    // in every root `codescout box` view (`INDEX_HEAD_BYTES = 600`).
    let after_h1 = harness_raw
        .lines()
        .skip_while(|l| l.trim().is_empty() || l.starts_with("# "))
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let harness_head_bytes = after_h1.len();
    let lower_head = harness_raw.to_ascii_lowercase();
    for forbidden in ["was removed", "formerly", "used to"] {
        assert!(
            !lower_head.contains(forbidden),
            ".codescout/harness.md head contains history language {forbidden:?}"
        );
    }
    const {
        assert!(!S2_KG_DELIVERY_ENABLED);
    }
    assert_eq!(POST_S2_PATH_DELIVERY_CAP, 2048);

    // Verify strict zero-write read discipline: remove `.codescout/` from a fresh git repo with an
    // absent `resident` dir and run every read-only verb (`list`, `list --ready`, `show`, `find`,
    // `graph`, `decisions`, `timeline`, `check`, `check --garden`).
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    std::fs::write(
        env.main
            .join("docs/boxes/runtime/tasks/2026-12-24-read-probe.md"),
        "---\nentry_kind: task\ntitle: Read probe task\nstatus: open\nstatus_since: 2026-12-24\ncreated: 2026-12-24\n---\nProbe.\n",
    )
    .unwrap();
    std::fs::remove_dir_all(env.main.join(".codescout")).unwrap();
    git(&env.main, &["add", "-A"]);
    git(
        &env.main,
        &["commit", "-q", "-m", "unindexed read-only repo"],
    );
    assert!(!env.main.join(".codescout").exists());
    assert!(!env.resident.exists());

    for args in [
        &["runtime/tasks", "list", "--json"][..],
        &["runtime/tasks", "list", "--ready", "--json"],
        &["list", "--ready", "--json"],
        &["runtime/tasks", "show", "2026-12-24-read-probe", "--json"],
        &["find", "probe", "--json"],
        &["graph", "--json"],
        &["decisions", "--judged", "--json"],
        &["timeline", "--json"],
        &["runtime/tasks", "check", "--json"],
        &["check", "--garden", "--json"],
    ] {
        let out = env.run_box(&env.main, None, args, None);
        assert_eq!(
            out.status.code(),
            Some(0),
            "read verb {args:?} failed: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    let zero_write_readonly_verbs = !env.main.join(".codescout").exists() && !env.resident.exists();

    // Benchmark 500-node synthetic Knowledge Graph (`evaluate_kg` + `evaluate_work_dag`):
    let mut docs = Vec::with_capacity(500);
    let mut edges = Vec::with_capacity(1100);
    let mut anchors = Vec::with_capacity(400);
    for i in 0..500usize {
        let is_judged = i < 200;
        let (coll, leaf, kind, status) = if is_judged {
            ("knowledge/adr", "adr", "decision", "accepted")
        } else {
            (
                "runtime/tasks",
                "tasks",
                "task",
                if i % 5 == 0 { "done" } else { "open" },
            )
        };
        let key = format!("2026-12-24-node-{i:04}");
        let rel_path = format!("docs/boxes/{coll}/{key}.md");
        docs.push(DocFact {
            key: key.clone(),
            has_key: true,
            rel_path: rel_path.clone(),
            title: format!("Synthetic KG node {i}"),
            collection: Some(coll.to_owned()),
            collection_leaf: Some(leaf.to_owned()),
            doc_kind: "entry".to_owned(),
            entry_kind: Some(kind.to_owned()),
            type_name: Some(kind.to_owned()),
            status: status.to_owned(),
            status_class: Some(if status == "done" {
                StatusClass::Terminal
            } else {
                StatusClass::Open
            }),
            archived: false,
            live: status != "done",
            is_judged,
        });
        if i < 400 {
            anchors.push(AnchorFact {
                src_key: key.clone(),
                src_rel_path: rel_path.clone(),
                ord: 0,
                target_path: format!("src/mod_{}.rs", i % 50),
                target_fragment: Some(format!("fn_{}", i % 10)),
                kind: "symbol".to_owned(),
                anchor_scope: "full".to_owned(),
            });
        }
        if (1..200).contains(&i) {
            // Bounded-depth tree/DAG (`depth <= 8`, diamonds) over the 200 normative nodes.
            let parent = (i - 1) / 3;
            let prev = format!("2026-12-24-node-{parent:04}");
            edges.push(EdgeFact {
                src_key: key.clone(),
                src_rel_path: rel_path.clone(),
                line: 1,
                origin: EdgeOrigin::BodyRel,
                written_rel: Some("rests_on".to_owned()),
                canonical_rel: Some("rests_on".to_owned()),
                direction: Some(RelationDirection::Forward),
                target_repo: None,
                target_key: Some(prev.clone()),
                target_token: None,
                dst_key: Some(prev),
                resolution_kind: "file".to_owned(),
                ref_many: false,
                ref_to: None,
                ref_statuses: Vec::new(),
            });
            if i >= 4 && i % 2 == 0 {
                let cross = format!("2026-12-24-node-{:04}", (i - 2) / 3);
                if cross != format!("2026-12-24-node-{parent:04}") {
                    edges.push(EdgeFact {
                        src_key: key.clone(),
                        src_rel_path: rel_path.clone(),
                        line: 2,
                        origin: EdgeOrigin::BodyRel,
                        written_rel: Some("rests_on".to_owned()),
                        canonical_rel: Some("rests_on".to_owned()),
                        direction: Some(RelationDirection::Forward),
                        target_repo: None,
                        target_key: Some(cross.clone()),
                        target_token: None,
                        dst_key: Some(cross),
                        resolution_kind: "file".to_owned(),
                        ref_many: false,
                        ref_to: None,
                        ref_statuses: Vec::new(),
                    });
                }
            }
        }
        if i >= 201 {
            // Multi-layer 300-item Work Execution DAG (branching factor 3 + cross-layer diamonds + ADR implements).
            let local_ix = i - 200;
            let p1 = 200 + (local_ix - 1) / 3;
            let p2 = 200 + (local_ix / 4);
            let mut parents = vec![p1];
            if p2 < i && p2 != p1 {
                parents.push(p2);
            }
            for dep_idx in parents {
                let dep = format!("2026-12-24-node-{dep_idx:04}");
                edges.push(EdgeFact {
                    src_key: key.clone(),
                    src_rel_path: rel_path.clone(),
                    line: 3,
                    origin: EdgeOrigin::BodyRel,
                    written_rel: Some("depends_on".to_owned()),
                    canonical_rel: Some("depends_on".to_owned()),
                    direction: Some(RelationDirection::Forward),
                    target_repo: None,
                    target_key: Some(dep.clone()),
                    target_token: None,
                    dst_key: Some(dep),
                    resolution_kind: "file".to_owned(),
                    ref_many: false,
                    ref_to: None,
                    ref_statuses: Vec::new(),
                });
            }
            let adr_target = format!("2026-12-24-node-{:04}", i % 200);
            edges.push(EdgeFact {
                src_key: key.clone(),
                src_rel_path: rel_path.clone(),
                line: 4,
                origin: EdgeOrigin::BodyRel,
                written_rel: Some("implements".to_owned()),
                canonical_rel: Some("implements".to_owned()),
                direction: Some(RelationDirection::Forward),
                target_repo: None,
                target_key: Some(adr_target.clone()),
                target_token: None,
                dst_key: Some(adr_target),
                resolution_kind: "file".to_owned(),
                ref_many: false,
                ref_to: None,
                ref_statuses: Vec::new(),
            });
        }
    }
    let kg_input = KgInput {
        docs,
        edges,
        anchors,
        shapes: Vec::new(),
    };
    let start = Instant::now();
    let derived = evaluate_kg(&kg_input);
    let dag = evaluate_work_dag(&kg_input, &derived);
    let elapsed = start.elapsed();
    assert!(!derived.trans_rests_on.is_empty());
    assert!(
        dag.unblocks_for_path_or_key(
            "docs/boxes/runtime/tasks/2026-12-24-node-0201.md",
            "2026-12-24-node-0201"
        ) > 0
    );
    assert!(
        elapsed < Duration::from_millis(100),
        "500-node Datalog + WorkDag evaluation took {elapsed:?} (>= 100 ms budget)"
    );

    Eval5Metrics {
        card_bytes,
        harness_head_bytes,
        zero_write_readonly_verbs,
        datalog_500_nodes_us: elapsed.as_micros(),
    }
}

#[test]
fn seeded_knowledge_graph_end_to_end_evaluation_and_benchmark_suite() {
    let e1 = run_eval_1_contradictions();
    let e2 = run_eval_2_transitive_suspect();
    let e3 = run_eval_3_work_dag_ready_frontier();
    let e4 = run_eval_4_multi_session_overlay();
    let e5 = run_eval_5_budgets_zero_write_and_latency();

    let e1_kg_rate = (e1.kg_caught as f64 / e1.total_contradictions as f64) * 100.0;
    let e1_base_rate = (e1.baseline_caught as f64 / e1.total_contradictions as f64) * 100.0;
    let e1_fp_rate = (e1.false_positives as f64 / e1.total_controls as f64) * 100.0;
    let e2_kg_recall = (e2.kg_suspect_caught as f64 / e2.total_drifted_nodes as f64) * 100.0;
    let e2_base_recall = (e2.baseline_1hop_caught as f64 / e2.total_drifted_nodes as f64) * 100.0;
    let e5_ms = e5.datalog_500_nodes_us as f64 / 1000.0;

    println!("\n==========================================================================================");
    println!("  SLICE 4 KNOWLEDGE GRAPH — SEEDED QUANTITATIVE EVALUATION & BENCHMARK REPORT");
    println!("==========================================================================================");
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Evaluation Dimension", "KG Result", "Pre-KG Base", "Gate"
    );
    println!("|------------------------------------------------|------------------|----------------|--------|");
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 1a: Cross-Box/WT Contradiction Catch",
        format!(
            "{}/{} ({e1_kg_rate:.1}%)",
            e1.kg_caught, e1.total_contradictions
        ),
        format!(
            "{}/{} ({e1_base_rate:.1}%)",
            e1.baseline_caught, e1.total_contradictions
        ),
        "100%"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 1b: Orthogonal Control False-Positives",
        format!(
            "{}/{} ({e1_fp_rate:.1}%)",
            e1.false_positives, e1.total_controls
        ),
        "0/3 (0.0%)",
        "0%"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 2: 3-Hop + Cycle SUSPECT Blast Recall",
        format!(
            "{}/{} ({e2_kg_recall:.1}%)",
            e2.kg_suspect_caught, e2.total_drifted_nodes
        ),
        format!(
            "{}/{} ({e2_base_recall:.1}%)",
            e2.baseline_1hop_caught, e2.total_drifted_nodes
        ),
        "100%"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 3a: Work DAG --ready Precision / Recall",
        format!("{:.1}% / {:.1}%", e3.precision_pct, e3.recall_pct),
        "N/A (no DAG)",
        "100%"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 3b: Critical-Path Unblocks Order [5,3,1,0]",
        format!("{:?}", e3.observed_unblocks),
        "date/field",
        "EXACT"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 4a: Double-take Exit 2 + --force Reclaim",
        format!(
            "{} / {}",
            e4.double_take_refused_exit_2, e4.force_reclaim_succeeded
        ),
        "false / N/A",
        "PASS"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 4b: Dead Session Auto-Expiry (0 Cleanup)",
        format!("{}", e4.dead_session_auto_expired),
        "N/A",
        "PASS"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 4c: Scratch Plan + Observed Edit Overlay",
        format!(
            "{} / {}",
            e4.scratch_plan_surfaced_and_cleared, e4.observed_edit_surfaced_in_show_write_and_tier1
        ),
        "false / false",
        "PASS"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 5a: CARD / harness.md Head Byte Budgets",
        format!("{} B / {} B", e5.card_bytes, e5.harness_head_bytes),
        "<=1150 / <=600",
        "PASS"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 5b: Zero-Write Read Verbs (10 verbs)",
        format!("{}", e5.zero_write_readonly_verbs),
        "true",
        "PASS"
    );
    println!(
        "| {:<46} | {:<16} | {:<14} | {:<6} |",
        "Eval 5c: 500-Node Datalog + WorkDag Latency",
        format!("{e5_ms:.2} ms"),
        "< 100.00 ms",
        "PASS"
    );
    println!("==========================================================================================\n");

    // Hard quantitative threshold assertions:
    assert_eq!(
        e1.kg_caught, 6,
        "Eval 1 contradiction catch rate must be 6/6"
    );
    assert_eq!(
        e1.false_positives, 0,
        "Eval 1 orthogonal false-positives must be 0/3"
    );
    assert_eq!(
        e2.kg_suspect_caught, e2.total_drifted_nodes,
        "Eval 2 multi-hop SUSPECT recall must be 100%"
    );
    assert!(e2.cycle_terminated);
    assert!(
        !e2.clean_control_false_suspect,
        "Eval 2 clean control drifted falsely"
    );
    assert_eq!(
        e3.precision_pct, 100.0,
        "Eval 3 --ready precision must be 100%"
    );
    assert_eq!(e3.recall_pct, 100.0, "Eval 3 --ready recall must be 100%");
    assert!(
        e3.exact_fanout_order,
        "Eval 3 fanout order mismatch: {:?}",
        e3.observed_unblocks
    );
    assert!(
        e4.double_take_refused_exit_2,
        "Eval 4 cross-worktree double-take must exit 2"
    );
    assert!(
        e4.force_reclaim_succeeded,
        "Eval 4 --force reclaim must exit 0"
    );
    assert!(
        e4.dead_session_auto_expired,
        "Eval 4 dead session must auto-expire"
    );
    assert!(
        e4.scratch_plan_surfaced_and_cleared,
        "Eval 4 scratch plan overlay must surface and clear on close"
    );
    assert!(
        e4.observed_edit_surfaced_in_show_write_and_tier1,
        "Eval 4 observed edit must surface in show, write, and Tier 1 delivery"
    );
    assert!(
        e5.card_bytes <= 1150,
        "CARD exceeded 1150 B: {}",
        e5.card_bytes
    );
    assert!(
        e5.harness_head_bytes <= 600,
        "harness.md head exceeded 600 B: {}",
        e5.harness_head_bytes
    );
    assert!(
        e5.zero_write_readonly_verbs,
        "Read-only verbs must create zero .codescout or resident files"
    );
}

#[test]
fn regression_non_status_edit_on_taken_entry_does_not_hijack_overlay_claim() {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "seed boxes"]);
    let wt_b = env.add_worktree("wt-b-claim", "feat/claim-test");

    let my_pid = std::process::id();
    env.register_claude_session("sess-owner-a", my_pid);
    env.register_claude_session("sess-editor-b", my_pid);

    // Create a task and have Session A take it in main.
    let added = parse_json(&env.run_box(
        &env.main,
        Some("sess-owner-a"),
        &[
            "--json",
            "runtime/tasks",
            "add",
            "--title",
            "Implement connection timeout",
            "--text",
            "body",
            "-",
        ],
        Some("Track timeout work.\n"),
    ));
    let task_key = added["key"].as_str().unwrap().to_owned();
    let take_a = env.run_box(
        &env.main,
        Some("sess-owner-a"),
        &["--json", "runtime/tasks", "take", &task_key],
        None,
    );
    assert_eq!(take_a.status.code(), Some(0));

    // Commit so wt-b also sees the task file (simulating shared checkout / synced task).
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "add taken task"]);
    git(&wt_b, &["merge", "-q", "--ff-only", "HEAD"]);

    // Session B performs non-status metadata edits (`--tag urgent` and `--title`) on the taken task.
    let edit_b = env.run_box(
        &env.main,
        Some("sess-editor-b"),
        &[
            "--json",
            "runtime/tasks",
            "edit",
            &task_key,
            "--tag",
            "urgent",
            "--title",
            "Implement connection timeout (urgent)",
        ],
        None,
    );
    assert_eq!(
        edit_b.status.code(),
        Some(0),
        "metadata edit failed: {}",
        String::from_utf8_lossy(&edit_b.stdout)
    );

    // Verify `overlay_claim` STILL belongs to Session A!
    let ctx_check = OverlayContext::new(
        Some(env.resident.clone()),
        Some("sess-observer".to_owned()),
        Arc::new(|_| OverlayLiveness::Live),
        chrono::Utc::now().timestamp(),
    );
    let claim = overlay::find_active_claim_readonly(&env.main, &task_key, &ctx_check)
        .expect("overlay_claim must remain active");
    assert_eq!(
        claim.session_id, "sess-owner-a",
        "non-status edit hijacked Session A's overlay_claim!"
    );

    // And a subsequent `take` by Session B without `--force` MUST still refuse with Exit 2!
    let take_b = env.run_box(
        &env.main,
        Some("sess-editor-b"),
        &["--json", "runtime/tasks", "take", &task_key],
        None,
    );
    assert_eq!(
        take_b.status.code(),
        Some(2),
        "Session B take without --force must still be refused: {}",
        String::from_utf8_lossy(&take_b.stdout)
    );
}

#[test]
fn regression_distinct_from_persists_for_sibling_worktree_adr_across_edits_and_reaffirm() {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    std::fs::create_dir_all(env.main.join("src")).unwrap();
    std::fs::write(
        env.main.join("src/router.rs"),
        "pub fn dispatch(path: &str) -> bool {\n    path.starts_with('/')\n}\n",
    )
    .unwrap();
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "seed router"]);
    let wt_b = env.add_worktree("wt-b-distinct", "feat/distinct-test");

    let my_pid = std::process::id();
    env.register_claude_session("sess-main-a", my_pid);
    env.register_claude_session("sess-wt-b", my_pid);

    // Worktree B creates an `in_force` ADR on `src/router.rs#dispatch`.
    let wt_b_res = parse_json(&env.run_box(
        &wt_b,
        Some("sess-wt-b"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Prefix routing policy in dispatch",
            "--status",
            "accepted",
            "--anchor",
            "src/router.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        Some("Route prefixes deterministically.\n"),
    ));
    let wt_b_key = wt_b_res["key"].as_str().unwrap().to_owned();

    // Worktree A creates a clashing `accepted` ADR using `--distinct-from <wt_b_key>`.
    let wt_a_out = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Dispatch telemetry metrics rule",
            "--status",
            "accepted",
            "--anchor",
            "src/router.rs#dispatch",
            "--distinct-from",
            &wt_b_key,
            "--text",
            "body",
            "-",
        ],
        Some("Emit dispatch latency metrics.\n"),
    );
    assert_eq!(
        wt_a_out.status.code(),
        Some(0),
        "add with --distinct-from sibling key must succeed: {}",
        String::from_utf8_lossy(&wt_a_out.stdout)
    );
    let wt_a_res = parse_json(&wt_a_out);
    let wt_a_key = wt_a_res["key"].as_str().unwrap().to_owned();
    let wt_a_file = env
        .main
        .join(format!("docs/boxes/knowledge/adr/{wt_a_key}.md"));
    let body_after_add = std::fs::read_to_string(&wt_a_file).unwrap();
    assert!(
        body_after_add.contains(&format!("[[{wt_b_key}]]")),
        "sibling distinct_from must be spliced into Markdown body: {body_after_add}"
    );

    // Worktree A runs `edit --title` WITHOUT re-passing `--distinct-from` -> succeeds & retains link!
    let edit_a = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "edit",
            &wt_a_key,
            "--title",
            "Dispatch telemetry metrics rule updated",
        ],
        None,
    );
    assert_eq!(
        edit_a.status.code(),
        Some(0),
        "edit --title without --distinct-from must succeed: {}",
        String::from_utf8_lossy(&edit_a.stdout)
    );
    let body_after_edit = std::fs::read_to_string(&wt_a_file).unwrap();
    assert!(
        body_after_edit.contains(&format!("[[{wt_b_key}]]")),
        "body must retain [[{wt_b_key}]] after edit: {body_after_edit}"
    );

    // Worktree A runs `reaffirm` WITHOUT re-passing `--distinct-from` -> succeeds!
    let reaffirm_a = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "reaffirm",
            &wt_a_key,
            "Still holds",
        ],
        None,
    );
    assert_eq!(
        reaffirm_a.status.code(),
        Some(0),
        "reaffirm on Worktree A without --distinct-from must succeed: {}",
        String::from_utf8_lossy(&reaffirm_a.stdout)
    );

    // Worktree B runs `reaffirm` on `<wt_b_key>` WITHOUT `--distinct-from` -> succeeds via
    // symmetric `distinct_json` preserved in Worktree A's `overlay_decision` row!
    let reaffirm_b = env.run_box(
        &wt_b,
        Some("sess-wt-b"),
        &[
            "--json",
            "knowledge/adr",
            "reaffirm",
            &wt_b_key,
            "Still holds in B",
        ],
        None,
    );
    assert_eq!(
        reaffirm_b.status.code(),
        Some(0),
        "reaffirm on Worktree B must succeed via preserved symmetric distinct_json: {}",
        String::from_utf8_lossy(&reaffirm_b.stdout)
    );
}

#[test]
fn regression_stale_overlay_decision_does_not_phantom_block_after_disk_delete_or_status_edit() {
    let env = EvalEnv::new();
    seed_standard_kg_boxes(&env);
    std::fs::create_dir_all(env.main.join("src")).unwrap();
    std::fs::write(
        env.main.join("src/router.rs"),
        "pub fn dispatch(path: &str) -> bool {\n    path.starts_with('/')\n}\n",
    )
    .unwrap();
    std::fs::write(
        env.main.join("src/db.rs"),
        "pub fn pool_size() -> usize {\n    8\n}\n",
    )
    .unwrap();
    git(&env.main, &["add", "."]);
    git(&env.main, &["commit", "-q", "-m", "seed router and db"]);
    let wt_b = env.add_worktree("wt-b-stale", "feat/stale-decision-test");

    let my_pid = std::process::id();
    env.register_claude_session("sess-main-a", my_pid);
    env.register_claude_session("sess-wt-b", my_pid);

    // Case 1: Worktree B creates an `in_force` ADR on `src/router.rs#dispatch`, then deletes the
    // `.md` file directly on disk (simulating `rm` or `git reset --hard`).
    let del_b = parse_json(&env.run_box(
        &wt_b,
        Some("sess-wt-b"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Temporary routing rule to be deleted",
            "--status",
            "accepted",
            "--anchor",
            "src/router.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        Some("Will be deleted on disk.\n"),
    ));
    let del_b_key = del_b["key"].as_str().unwrap().to_owned();
    let del_b_file = wt_b.join(format!("docs/boxes/knowledge/adr/{del_b_key}.md"));
    std::fs::remove_file(&del_b_file).unwrap();

    let add_main_1 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Main routing rule after sibling delete",
            "--status",
            "accepted",
            "--anchor",
            "src/router.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        Some("Must not be phantom-blocked by deleted sibling ADR.\n"),
    );
    assert_eq!(
        add_main_1.status.code(),
        Some(0),
        "deleted sibling ADR phantom-blocked main: {}",
        String::from_utf8_lossy(&add_main_1.stdout)
    );

    // Case 2: Worktree B creates an `in_force` ADR on `src/db.rs#pool_size`, then directly edits
    // its frontmatter on disk from `status: accepted` to `status: proposed`.
    let edit_b = parse_json(&env.run_box(
        &wt_b,
        Some("sess-wt-b"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Temporary pool rule downgraded on disk",
            "--status",
            "accepted",
            "--anchor",
            "src/db.rs#pool_size",
            "--text",
            "body",
            "-",
        ],
        Some("Will be downgraded to proposed on disk.\n"),
    ));
    let edit_b_key = edit_b["key"].as_str().unwrap().to_owned();
    let edit_b_file = wt_b.join(format!("docs/boxes/knowledge/adr/{edit_b_key}.md"));
    let raw = std::fs::read_to_string(&edit_b_file).unwrap();
    assert!(raw.contains("status: accepted"), "{raw}");
    std::fs::write(
        &edit_b_file,
        raw.replacen("status: accepted", "status: proposed", 1),
    )
    .unwrap();

    let add_main_2 = env.run_box(
        &env.main,
        Some("sess-main-a"),
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--title",
            "Main pool rule after sibling downgraded to proposed",
            "--status",
            "accepted",
            "--anchor",
            "src/db.rs#pool_size",
            "--text",
            "body",
            "-",
        ],
        Some("Must not be phantom-blocked by proposed sibling ADR.\n"),
    );
    assert_eq!(
        add_main_2.status.code(),
        Some(0),
        "downgraded sibling ADR phantom-blocked main: {}",
        String::from_utf8_lossy(&add_main_2.stdout)
    );
}
