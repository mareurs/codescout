//! The attachment step: run a fired concept grep through `SemanticSearch`
//! and render the hits the agent's grep did not already show. Never fails the
//! caller: every error becomes a `Decision` with an `Outcome`.

use super::detect::{detect, GrepEvent, GrepHits, Scope, Source, Verdict};
use crate::tools::{Tool, ToolContext};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const SEARCH_TIMEOUT: Duration = Duration::from_millis(1500);
// cap-class: NOT_A_CAP — hits asked of search_by_description for an advisory block that names the exact call returning the rest; the grep's own content is not cut
pub const SEARCH_LIMIT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    NotConcept,
    Off,
    /// The server withholds `search_by_description`, so the block it names cannot be followed.
    Withheld,
    /// Every search slot still runs an earlier (timed-out) search: this call searches nothing.
    Busy,
    Attached,
    NoHits,
    Timeout,
    SearchError,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AttachedHit {
    pub path: String,
    pub start_line: u64,
    pub end_line: u64,
    pub score: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Decision {
    pub source: Source,
    pub pattern: String,
    pub scope: Scope,
    pub verdict: Verdict,
    pub fired: bool,
    pub hits_in: Option<GrepHits>,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub attached: Vec<AttachedHit>,
    pub attached_bytes: usize,
    pub search_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub enabled: bool,
    /// Whether this server serves `search_by_description`; false attaches and searches nothing.
    pub search_served: bool,
    pub emit_block: bool,
    pub threshold: f32,
    pub floor: f32,
    pub force_search: bool,
}

/// Map the search result to an outcome, an error text and the hits to attach.
/// Drops hits scoring below `floor` (a hit with no score is kept) and hits in
/// a file the grep already showed.
pub(crate) fn classify(
    res: Result<anyhow::Result<Value>, tokio::time::error::Elapsed>,
    hits_in: Option<&GrepHits>,
    floor: f32,
) -> (Outcome, Option<String>, Vec<AttachedHit>) {
    let value = match res {
        Err(_) => return (Outcome::Timeout, None, Vec::new()),
        Ok(Err(e)) => return (Outcome::SearchError, Some(format!("{e:#}")), Vec::new()),
        Ok(Ok(v)) => v,
    };
    let attached: Vec<AttachedHit> = value
        .get("results")
        .and_then(Value::as_array)
        .map(|rs| {
            rs.iter()
                .filter_map(|r| {
                    let path = r.get("file_path")?.as_str()?.to_string();
                    let score = r.get("score").and_then(Value::as_f64);
                    if score.is_some_and(|s| s < f64::from(floor)) {
                        return None;
                    }
                    if hits_in.is_some_and(|h| h.files.contains(&path)) {
                        return None;
                    }
                    Some(AttachedHit {
                        path,
                        start_line: r.get("start_line").and_then(Value::as_u64).unwrap_or(0),
                        end_line: r.get("end_line").and_then(Value::as_u64).unwrap_or(0),
                        score,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if attached.is_empty() {
        (Outcome::NoHits, None, attached)
    } else {
        (Outcome::Attached, None, attached)
    }
}

pub fn render_block(hits_in: Option<&GrepHits>, query: &str, attached: &[AttachedHit]) -> String {
    let found = match hits_in {
        Some(h) if h.lines == 1 => "grep found 1 line".to_string(),
        Some(h) => format!("grep found {} lines", h.lines),
        None => "grep found an unknown number of lines".to_string(),
    };
    let mut out = format!(
        "{found}; this looks like a concept search, so search_by_description(\"{query}\") adds:"
    );
    for h in attached {
        // A hit with no line (0) names the file alone; no score drops the score column.
        out.push_str(&format!("\n  {}", h.path));
        if h.start_line > 0 {
            out.push_str(&format!(
                ":{}-{}",
                h.start_line,
                h.end_line.max(h.start_line)
            ));
        }
        if let Some(s) = h.score {
            out.push_str(&format!("  {s:.2}"));
        }
    }
    out
}

/// Decide, search when it fired, and render. The block is `Some` only for an
/// `Attached` outcome with `policy.emit_block`.
pub async fn attach(
    ctx: &ToolContext,
    event: GrepEvent,
    policy: &Policy,
) -> (Decision, Option<String>) {
    let verdict = detect(&event);
    let fired = verdict.fires(policy.threshold);
    let mut d = Decision {
        source: event.source,
        pattern: event.pattern.clone(),
        scope: event.scope.clone(),
        verdict,
        fired,
        hits_in: event.hits.clone(),
        outcome: Outcome::NotConcept,
        error: None,
        attached: Vec::new(),
        attached_bytes: 0,
        search_ms: None,
    };
    // Nothing in the index can answer a buffer or an outside-project grep.
    let unanswerable = matches!(event.scope, Scope::Buffer | Scope::Outside);
    if (!fired && !policy.force_search) || unanswerable {
        return (d, None);
    }
    if fired && !policy.enabled && !policy.force_search {
        d.outcome = Outcome::Off;
        return (d, None);
    }
    // The block names `search_by_description`: a server that withholds it cannot serve the call.
    if !policy.search_served {
        d.outcome = Outcome::Withheld;
        return (d, None);
    }
    // Timed-out searches keep running on their threads; bound how many may overlap.
    let Some(slot) = slots().try_take() else {
        d.outcome = Outcome::Busy;
        return (d, None);
    };
    let query = d
        .verdict
        .query
        .clone()
        .unwrap_or_else(|| event.pattern.clone());
    let mut input = json!({ "query": query, "limit": SEARCH_LIMIT });
    if let Scope::Path(p) | Scope::File(p) = &event.scope {
        input["path"] = json!(p);
    }
    let start = Instant::now();
    let owned = owned_ctx(ctx);
    let res = match canned_search() {
        Some(v) => Ok(Ok(v)),
        None => {
            run_with_timeout(SEARCH_TIMEOUT, move || async move {
                // Held until the search really finishes, not until the caller stops waiting.
                let _slot = slot;
                crate::tools::semantic::SemanticSearch
                    .call(input, &owned)
                    .await
            })
            .await
        }
    };
    d.search_ms = Some(start.elapsed().as_millis() as u64);
    let block = finish(&mut d, res, &query, policy);
    (d, block)
}

/// One throwaway search through [`attach`], so the cold embedder and index load does not land
/// on a real grep. It takes an in-flight slot like a real search (no free slot: `Busy`, nothing
/// ran), carries no log notifications, and writes no `concept_searches` row: the row is the
/// caller's, and no caller writes one for this.
pub async fn warm_up(ctx: &ToolContext) -> Decision {
    let event = GrepEvent {
        source: Source::McpGrep,
        pattern: "warm up".to_string(),
        ignore_case: false,
        fixed_string: false,
        pipe_alternates: true,
        scope: Scope::Project,
        hits: None,
    };
    let policy = Policy {
        enabled: true,
        search_served: true,
        emit_block: false,
        threshold: 0.0,
        floor: 0.0,
        force_search: true,
    };
    attach(ctx, event, &policy).await.0
}

/// Projects already warmed in this process; an entry is never removed after a real attempt, so a
/// failed warm-up is not retried.
fn warmed() -> &'static parking_lot::Mutex<std::collections::HashSet<std::path::PathBuf>> {
    static WARMED: std::sync::OnceLock<
        parking_lot::Mutex<std::collections::HashSet<std::path::PathBuf>>,
    > = std::sync::OnceLock::new();
    WARMED.get_or_init(Default::default)
}

/// The warm-up of this project's first fired concept search: `None` (and no cost) when the
/// switch is off, the server withholds `search_by_description` or the project was already
/// warmed; otherwise the throwaway search's decision. A `Busy` result (no slot free) does not
/// count as warmed. A failure is logged at debug level and stays final.
pub async fn warm_up_once(ctx: &ToolContext) -> Option<Decision> {
    if !ctx.agent.serves_search() {
        return None;
    }
    let (enabled, root) = ctx
        .agent
        .with_project_at(ctx.workspace_override.as_deref(), |p| {
            Ok((p.config.concept_search.enabled, p.root.clone()))
        })
        .await
        .ok()?;
    if !enabled || !warmed().lock().insert(root.clone()) {
        return None;
    }
    let d = warm_up(ctx).await;
    match d.outcome {
        Outcome::Busy => {
            warmed().lock().remove(&root);
        }
        Outcome::Timeout | Outcome::SearchError => {
            tracing::debug!(outcome = ?d.outcome, error = ?d.error, "concept search warm-up failed");
        }
        _ => {}
    }
    Some(d)
}

/// Start [`warm_up_once`] in the background; nothing waits for it.
pub fn spawn_warm_up(ctx: ToolContext) -> tokio::task::JoinHandle<Option<Decision>> {
    tokio::spawn(async move { warm_up_once(&ctx).await })
}

/// How many concept searches may run at once, timed-out ones included.
// cap-class: NOT_A_CAP — bounds concurrent background searches; a call over the bound attaches no advisory block, and the grep's own result is never cut
const MAX_IN_FLIGHT: usize = 2;

/// A counter of running searches; a [`Slot`] is one of them.
pub(crate) struct Slots {
    taken: std::sync::atomic::AtomicUsize,
    max: usize,
}

/// One running search; frees its place when dropped.
pub(crate) struct Slot(std::sync::Arc<Slots>);

impl Slots {
    pub(crate) fn new(max: usize) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Slots {
            taken: std::sync::atomic::AtomicUsize::new(0),
            max,
        })
    }

    pub(crate) fn try_take(self: &std::sync::Arc<Self>) -> Option<Slot> {
        use std::sync::atomic::Ordering::{AcqRel, Acquire};
        let mut n = self.taken.load(Acquire);
        loop {
            if n >= self.max {
                return None;
            }
            match self.taken.compare_exchange_weak(n, n + 1, AcqRel, Acquire) {
                Ok(_) => return Some(Slot(self.clone())),
                Err(now) => n = now,
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0
            .taken
            .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

#[cfg(not(test))]
fn slots() -> std::sync::Arc<Slots> {
    static SLOTS: std::sync::OnceLock<std::sync::Arc<Slots>> = std::sync::OnceLock::new();
    SLOTS.get_or_init(|| Slots::new(MAX_IN_FLIGHT)).clone()
}

#[cfg(test)]
tokio::task_local! {
    /// Test seam: the slot pool of the scoped future, so a test holds every slot without
    /// starving the tests that run beside it.
    pub(crate) static SLOT_POOL: std::sync::Arc<Slots>;
}

/// Tests without a scoped pool share one that is never full.
#[cfg(test)]
fn slots() -> std::sync::Arc<Slots> {
    static SLOTS: std::sync::OnceLock<std::sync::Arc<Slots>> = std::sync::OnceLock::new();
    SLOT_POOL
        .try_with(std::sync::Arc::clone)
        .unwrap_or_else(|_| SLOTS.get_or_init(|| Slots::new(1 << 20)).clone())
}

#[cfg(test)]
tokio::task_local! {
    /// Test seam: a canned `search_by_description` result for the scoped future, so a test
    /// reaches the attached path without an embedder.
    pub(crate) static CANNED_SEARCH: Value;
}

/// The canned search result of the current test scope, `None` in production and elsewhere.
#[cfg(test)]
fn canned_search() -> Option<Value> {
    CANNED_SEARCH.try_with(Value::clone).ok()
}

#[cfg(not(test))]
fn canned_search() -> Option<Value> {
    None
}

/// Record the search result on the decision and render the block: `Some`
/// only for an `Attached` outcome with `policy.emit_block`.
pub(crate) fn finish(
    d: &mut Decision,
    res: Result<anyhow::Result<Value>, tokio::time::error::Elapsed>,
    query: &str,
    policy: &Policy,
) -> Option<String> {
    let (outcome, error, attached) = classify(res, d.hits_in.as_ref(), policy.floor);
    d.outcome = outcome;
    d.error = error;
    d.attached = attached;
    if outcome != Outcome::Attached {
        return None;
    }
    let block = render_block(d.hits_in.as_ref(), query, &d.attached);
    d.attached_bytes = block.len();
    policy.emit_block.then_some(block)
}

/// Run `make()`'s future under `limit`. The search body can block its
/// poll (synchronous vector-store work), and `timeout` only fires when a poll
/// returns, so the future runs on a blocking-pool thread inside its own
/// `current_thread` runtime and the caller waits on the join handle: the wait
/// ends at the timeout on any runtime flavour. Using an isolated runtime keeps
/// the outer runtime's shutdown from waking the search's timers with
/// "A Tokio 1.x context was found, but it is being shutdown".
/// A timed-out search is not cancelled; it finishes on its thread and its
/// result is dropped.
async fn run_with_timeout<F, Fut>(
    limit: Duration,
    make: F,
) -> Result<anyhow::Result<Value>, tokio::time::error::Elapsed>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = anyhow::Result<Value>>,
{
    let task = tokio::task::spawn_blocking(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| anyhow::anyhow!("search runtime failed: {e}"))?;
        let result = rt.block_on(make());
        rt.shutdown_background();
        result
    });
    tokio::time::timeout(limit, task)
        .await
        .map(|joined| joined.unwrap_or_else(|e| Err(anyhow::anyhow!("search task failed: {e}"))))
}

/// A `'static` copy of the context for the search thread (every field is a
/// shared handle).
fn owned_ctx(ctx: &ToolContext) -> ToolContext {
    ToolContext {
        agent: ctx.agent.clone(),
        lsp: ctx.lsp.clone(),
        output_buffer: ctx.output_buffer.clone(),
        // No log notifications from a search the agent did not ask for.
        progress: None,
        peer: ctx.peer.clone(),
        section_coverage: ctx.section_coverage.clone(),
        guide_hints_emitted: ctx.guide_hints_emitted.clone(),
        workspace_override: ctx.workspace_override.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Agent;
    use crate::lsp::LspManager;
    use crate::tools::ToolContext;

    async fn ctx_in(dir: &std::path::Path) -> ToolContext {
        let agent = Agent::new(Some(dir.to_path_buf())).await.unwrap();
        ToolContext {
            agent,
            lsp: LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        }
    }

    fn ev(pattern: &str) -> GrepEvent {
        GrepEvent {
            source: Source::McpGrep,
            pattern: pattern.to_string(),
            ignore_case: false,
            fixed_string: false,
            pipe_alternates: true,
            scope: Scope::Project,
            hits: Some(GrepHits {
                lines: 3,
                files: vec!["src/a.rs".to_string()],
            }),
        }
    }

    fn policy(enabled: bool) -> Policy {
        Policy {
            enabled,
            search_served: true,
            emit_block: true,
            threshold: super::super::detect::THRESHOLD,
            floor: super::super::detect::FLOOR_SCORE,
            force_search: false,
        }
    }

    #[test]
    fn render_block_exact_text() {
        let hits = GrepHits {
            lines: 4,
            files: vec![],
        };
        let attached = vec![
            AttachedHit {
                path: "src/x.rs".into(),
                start_line: 10,
                end_line: 20,
                score: Some(0.8765),
            },
            AttachedHit {
                path: "docs/y.md".into(),
                start_line: 1,
                end_line: 5,
                score: None,
            },
        ];
        assert_eq!(
            render_block(Some(&hits), "route forward resume", &attached),
            "grep found 4 lines; this looks like a concept search, so search_by_description(\"route forward resume\") adds:\n  src/x.rs:10-20  0.88\n  docs/y.md:1-5"
        );
        let one = GrepHits {
            lines: 1,
            files: vec![],
        };
        let no_line = vec![AttachedHit {
            path: "z.md".into(),
            start_line: 0,
            end_line: 0,
            score: Some(0.5),
        }];
        assert_eq!(
            render_block(Some(&one), "q q", &no_line),
            "grep found 1 line; this looks like a concept search, so search_by_description(\"q q\") adds:\n  z.md  0.50"
        );
        assert!(render_block(None, "q q", &attached)
            .starts_with("grep found an unknown number of lines; this looks"));
    }

    #[tokio::test]
    async fn a_vetoed_event_is_not_concept_and_searches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let (d, block) = attach(&ctx, ev("CREATE TABLE"), &policy(true)).await;
        assert_eq!(d.outcome, Outcome::NotConcept);
        assert_eq!(d.search_ms, None);
        assert!(block.is_none());
    }

    #[tokio::test]
    async fn a_fired_event_with_the_switch_off_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let (d, block) = attach(&ctx, ev("route|forward|resume"), &policy(false)).await;
        assert!(d.fired);
        assert_eq!(d.outcome, Outcome::Off);
        assert_eq!(d.search_ms, None);
        assert!(block.is_none());
    }

    fn canned_hit() -> Value {
        json!({"results": [
            {"file_path": "src/keep.rs", "start_line": 5, "end_line": 6, "score": 0.7}
        ]})
    }

    #[tokio::test]
    async fn a_server_that_withholds_the_search_attaches_and_searches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let mut p = policy(true);
        let (d, block) = CANNED_SEARCH
            .scope(canned_hit(), attach(&ctx, ev("route|forward|resume"), &p))
            .await;
        assert_eq!(d.outcome, Outcome::Attached, "control: served attaches");
        assert!(block.is_some());

        p.search_served = false;
        let (d, block) = CANNED_SEARCH
            .scope(canned_hit(), attach(&ctx, ev("route|forward|resume"), &p))
            .await;
        assert!(d.fired);
        assert_eq!(d.outcome, Outcome::Withheld);
        assert_eq!(d.search_ms, None);
        assert!(d.attached.is_empty());
        assert!(block.is_none());
    }

    /// A context whose project carries the `[concept_search]` switch as given; the config is
    /// written before the agent reads it.
    async fn ctx_with_switch(dir: &std::path::Path, enabled: bool) -> ToolContext {
        std::fs::create_dir_all(dir.join(".codescout")).unwrap();
        std::fs::write(
            dir.join(".codescout/project.toml"),
            format!("[project]\nname = \"warm\"\n\n[concept_search]\nenabled = {enabled}\n"),
        )
        .unwrap();
        ctx_in(dir).await
    }

    #[tokio::test]
    async fn a_warm_up_with_the_switch_off_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_switch(dir.path(), false).await;
        let pool = Slots::new(MAX_IN_FLIGHT);
        let out = SLOT_POOL
            .scope(
                pool.clone(),
                CANNED_SEARCH.scope(canned_hit(), warm_up_once(&ctx)),
            )
            .await;
        assert!(
            out.is_none(),
            "the switch is off, yet the warm-up ran: {out:?}"
        );
        // Off costs nothing: not even the once-guard is marked, so turning it on later warms.
        let root = ctx.agent.project_root().await.unwrap();
        assert!(!warmed().lock().contains(&root));
    }

    #[tokio::test]
    async fn a_warm_up_on_a_server_withholding_search_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_switch(dir.path(), true).await;
        ctx.agent.withhold_search();
        let out = CANNED_SEARCH.scope(canned_hit(), warm_up_once(&ctx)).await;
        assert!(out.is_none(), "{out:?}");
    }

    #[tokio::test]
    async fn a_warm_up_runs_once_per_project_and_adds_no_block() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_switch(dir.path(), true).await;
        let first = CANNED_SEARCH.scope(canned_hit(), warm_up_once(&ctx)).await;
        let d = first.expect("the first warm-up runs");
        assert_eq!(d.outcome, Outcome::Attached);
        let second = CANNED_SEARCH.scope(canned_hit(), warm_up_once(&ctx)).await;
        assert!(second.is_none(), "a second warm-up ran: {second:?}");
    }

    #[tokio::test]
    async fn a_warm_up_takes_a_slot_and_is_skipped_when_none_is_free() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_switch(dir.path(), true).await;
        let pool = Slots::new(1);
        let held = pool.try_take().expect("a free slot");
        let run = || {
            SLOT_POOL.scope(
                pool.clone(),
                CANNED_SEARCH.scope(canned_hit(), warm_up_once(&ctx)),
            )
        };
        let d = run().await.expect("the attempt is made");
        assert_eq!(d.outcome, Outcome::Busy);
        assert_eq!(d.search_ms, None, "a busy warm-up searches nothing");
        // A skipped warm-up is not a spent one: with a free slot the next attempt runs.
        drop(held);
        let d = run()
            .await
            .expect("a skipped warm-up does not use up the guard");
        assert_eq!(d.outcome, Outcome::Attached);
    }

    #[tokio::test]
    async fn a_failed_warm_up_is_not_retried() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_switch(dir.path(), true).await;
        // No canned result: the real search runs and fails (no index here).
        let d = warm_up_once(&ctx).await.expect("the warm-up runs");
        assert_ne!(d.outcome, Outcome::Attached, "{d:?}");
        assert!(
            warm_up_once(&ctx).await.is_none(),
            "a failed warm-up was retried"
        );
    }

    #[tokio::test]
    async fn with_every_slot_held_a_fired_event_records_busy_and_searches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let pool = Slots::new(MAX_IN_FLIGHT);
        let held: Vec<Slot> = (0..MAX_IN_FLIGHT)
            .map(|_| pool.try_take().expect("a free slot"))
            .collect();
        let p = policy(true);
        let run = |pool: std::sync::Arc<Slots>| {
            SLOT_POOL.scope(
                pool,
                CANNED_SEARCH.scope(canned_hit(), attach(&ctx, ev("route|forward|resume"), &p)),
            )
        };
        let (d, block) = run(pool.clone()).await;
        assert!(d.fired);
        assert_eq!(d.outcome, Outcome::Busy);
        assert_eq!(d.search_ms, None);
        assert!(block.is_none());

        drop(held);
        let (d, _) = run(pool.clone()).await;
        assert_eq!(d.outcome, Outcome::Attached, "a freed slot searches again");
        assert!(
            pool.try_take().is_some(),
            "the slot is returned after the search"
        );
    }

    #[tokio::test]
    async fn a_timed_out_search_keeps_its_slot_until_it_finishes() {
        let pool = Slots::new(1);
        let slot = pool.try_take().unwrap();
        let res = run_with_timeout(Duration::from_millis(100), move || async move {
            let _slot = slot;
            std::thread::sleep(Duration::from_millis(700));
            Ok(json!({"results": []}))
        })
        .await;
        assert!(res.is_err(), "expected Elapsed");
        assert!(pool.try_take().is_none(), "still held after the timeout");
        tokio::time::sleep(Duration::from_millis(1200)).await;
        assert!(pool.try_take().is_some(), "released after the search ended");
    }

    #[tokio::test]
    async fn classify_maps_elapsed_err_empty_and_filtered() {
        let elapsed = tokio::time::timeout(Duration::ZERO, std::future::pending::<()>())
            .await
            .unwrap_err();
        let (o, e, a) = classify(Err(elapsed), None, 0.0);
        assert_eq!((o, e, a.len()), (Outcome::Timeout, None, 0));

        let (o, e, _) = classify(Ok(Err(anyhow::anyhow!("no index"))), None, 0.0);
        assert_eq!(o, Outcome::SearchError);
        assert_eq!(e.as_deref(), Some("no index"));

        let (o, e, a) = classify(Ok(Ok(json!({"results": []}))), None, 0.0);
        assert_eq!((o, e, a.len()), (Outcome::NoHits, None, 0));

        let hits_in = GrepHits {
            lines: 2,
            files: vec!["src/seen.rs".to_string()],
        };
        let v = json!({"results": [
            {"file_path": "src/low.rs", "start_line": 1, "end_line": 2, "score": 0.1},
            {"file_path": "src/seen.rs", "start_line": 3, "end_line": 4, "score": 0.9},
            {"file_path": "src/keep.rs", "start_line": 5, "end_line": 6, "score": 0.7},
        ]});
        let (o, e, a) = classify(Ok(Ok(v)), Some(&hits_in), 0.3);
        assert_eq!(o, Outcome::Attached);
        assert_eq!(e, None);
        assert_eq!(
            a,
            vec![AttachedHit {
                path: "src/keep.rs".into(),
                start_line: 5,
                end_line: 6,
                score: Some(0.7)
            }]
        );
    }

    fn decision() -> Decision {
        let e = ev("route|forward|resume");
        Decision {
            source: e.source,
            pattern: e.pattern.clone(),
            scope: e.scope.clone(),
            verdict: detect(&e),
            fired: true,
            hits_in: e.hits,
            outcome: Outcome::NotConcept,
            error: None,
            attached: Vec::new(),
            attached_bytes: 0,
            search_ms: Some(1),
        }
    }

    fn found() -> Result<anyhow::Result<Value>, tokio::time::error::Elapsed> {
        Ok(Ok(json!({"results": [
            {"file_path": "src/keep.rs", "start_line": 5, "end_line": 6, "score": 0.7}
        ]})))
    }

    #[test]
    fn finish_emits_the_block_with_the_query_only_when_asked() {
        let mut p = policy(true);
        let mut d = decision();
        let block = finish(&mut d, found(), "route forward resume", &p).unwrap();
        assert_eq!(d.outcome, Outcome::Attached);
        assert_eq!(d.attached_bytes, block.len());
        assert!(block.contains("search_by_description(\"route forward resume\")"));
        assert!(!block.contains("route|forward|resume"));

        p.emit_block = false;
        let mut d = decision();
        assert!(finish(&mut d, found(), "route forward resume", &p).is_none());
        assert_eq!(d.outcome, Outcome::Attached);
        assert!(d.attached_bytes > 0);
    }

    #[tokio::test]
    async fn finish_leaves_no_block_and_no_bytes_without_hits() {
        let elapsed = tokio::time::timeout(Duration::ZERO, std::future::pending::<()>())
            .await
            .unwrap_err();
        let cases = [
            (Ok(Ok(json!({"results": []}))), Outcome::NoHits),
            (Ok(Err(anyhow::anyhow!("boom"))), Outcome::SearchError),
            (Err(elapsed), Outcome::Timeout),
        ];
        for (res, want) in cases {
            let mut d = decision();
            assert!(finish(&mut d, res, "q q", &policy(true)).is_none());
            assert_eq!(d.outcome, want);
            assert_eq!(d.attached_bytes, 0);
        }
    }

    #[tokio::test]
    async fn force_search_searches_a_vetoed_event_but_never_buffer_or_outside() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let mut p = policy(true);
        p.force_search = true;
        let (d, _) = attach(&ctx, ev("CREATE TABLE"), &p).await;
        assert!(!d.fired);
        assert!(d.search_ms.is_some());
        for scope in [Scope::Buffer, Scope::Outside] {
            let mut e = ev("route|forward|resume");
            e.scope = scope;
            let (d, block) = attach(&ctx, e, &p).await;
            assert_eq!(d.outcome, Outcome::NotConcept);
            assert_eq!(d.search_ms, None);
            assert!(block.is_none());
        }
    }

    #[tokio::test]
    async fn a_file_scope_is_vetoed_unless_forced_and_then_searches_that_file() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let mut e = ev("route|forward|resume");
        e.scope = Scope::File("src/main.rs".to_string());
        let (d, block) = attach(&ctx, e.clone(), &policy(true)).await;
        assert!(!d.fired);
        assert_eq!(d.verdict.reason, "scope_file");
        assert_eq!(d.outcome, Outcome::NotConcept);
        assert_eq!(d.search_ms, None);
        assert!(block.is_none());
        let mut p = policy(true);
        p.force_search = true;
        let (d, _) = attach(&ctx, e, &p).await;
        assert!(!d.fired);
        assert!(d.search_ms.is_some());
    }

    #[tokio::test]
    async fn a_search_that_blocks_its_poll_is_cut_at_the_timeout() {
        let start = Instant::now();
        let res = run_with_timeout(Duration::from_millis(300), || async {
            std::thread::sleep(Duration::from_secs(3));
            Ok(json!({"results": []}))
        })
        .await;
        assert!(res.is_err(), "expected Elapsed");
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "waited {:?}",
            start.elapsed()
        );
    }

    #[tokio::test]
    async fn a_search_that_finishes_returns_its_value() {
        let res = run_with_timeout(SEARCH_TIMEOUT, || async { Ok(json!({"total": 1})) }).await;
        assert_eq!(res.unwrap().unwrap()["total"], 1);
    }

    #[test]
    fn a_timed_out_search_does_not_panic_when_the_outer_runtime_shuts_down() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static SAW_SHUTDOWN_PANIC: AtomicBool = AtomicBool::new(false);
        SAW_SHUTDOWN_PANIC.store(false, Ordering::SeqCst);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let res = rt.block_on(run_with_timeout(
            Duration::from_millis(20),
            move || async move {
                struct PanicFlag(std::sync::mpsc::Sender<bool>);
                impl Drop for PanicFlag {
                    fn drop(&mut self) {
                        if std::thread::panicking() {
                            SAW_SHUTDOWN_PANIC.store(true, Ordering::SeqCst);
                            let _ = self.0.send(true);
                        }
                    }
                }
                let _flag = PanicFlag(tx);
                tokio::time::sleep(Duration::from_secs(10)).await;
                Ok(json!({}))
            },
        ));
        assert!(res.is_err(), "expected timeout");
        rt.shutdown_timeout(Duration::from_millis(250));
        let panicked = SAW_SHUTDOWN_PANIC.load(Ordering::SeqCst) || rx.try_recv().unwrap_or(false);
        assert!(
            !panicked,
            "timed-out run_with_timeout panicked during runtime shutdown"
        );
    }

    #[tokio::test]
    async fn a_path_scope_reaches_the_search() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path()).await;
        let mut e = ev("route|forward|resume");
        e.scope = Scope::Path("/abs".to_string());
        let (d, block) = attach(&ctx, e, &policy(true)).await;
        assert!(block.is_none());
        assert_eq!(d.outcome, Outcome::SearchError);
        let err = d.error.unwrap();
        assert!(err.contains("Invalid path filter"), "error was {err}");
    }

    #[tokio::test]
    async fn a_fired_event_whose_search_fails_leaves_no_block() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::write(
            dir.path().join(".codescout/project.toml"),
            "[project]\nname = \"attach-test\"\n\n[embeddings]\n\
             model = \"openai:text-embedding-3-small\"\nurl = \"http://127.0.0.1:9/v1\"\n",
        )
        .unwrap();
        let ctx = ctx_in(dir.path()).await;
        let (d, block) = attach(&ctx, ev("route|forward|resume"), &policy(true)).await;
        assert!(block.is_none());
        assert!(
            matches!(
                d.outcome,
                Outcome::SearchError | Outcome::NoHits | Outcome::Timeout
            ),
            "outcome was {:?}",
            d.outcome
        );
        assert!(d.search_ms.is_some());
    }
}
