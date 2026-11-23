//! `codescout doc <verb>` — find/get/graph/state-at/create/update/move/link/event/augment/refresh.

use anyhow::{anyhow, Context, Result};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

use crate::cli::{open_ctx, CommonOpts};

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// Find artifacts by filter / tag / kind / semantic query.
    Find(FindArgs),
    /// Read one artifact by id.
    Get(GetArgs),
    /// BFS neighbourhood around an artifact.
    Graph(GraphArgs),
    /// Snapshot an artifact at a past commit or timestamp.
    #[command(name = "state-at")]
    StateAt(StateAtArgs),
    /// Create a new artifact.
    Create(CreateArgs),
    /// Update an existing artifact.
    Update(UpdateArgs),
    /// Move an artifact to a new path.
    Move(MoveArgs),
    /// Add a typed edge between two artifacts.
    Link(LinkArgs),
    /// Event log: `doc event list|create`.
    Event {
        #[command(subcommand)]
        verb: super::doc_event::Verb,
    },
    /// Attach or merge an augmentation.
    Augment(super::doc_augment::AugmentArgs),
    /// Refresh lifecycle: `doc refresh gather|list-stale`.
    Refresh {
        #[command(subcommand)]
        verb: super::doc_refresh::Verb,
    },
}

#[derive(Debug, Args)]
pub struct FindArgs {
    /// kind=eq filter, e.g. "tracker"
    #[arg(long)]
    pub kind: Option<String>,
    /// repeatable; each → {"tags":{"contains":<tag>}}
    #[arg(long = "tag")]
    pub tag: Vec<String>,
    /// status=eq filter; disables archived-hide default
    #[arg(long)]
    pub status: Option<String>,
    /// owner=eq filter (owners contains <owner>)
    #[arg(long)]
    pub owner: Option<String>,
    /// topic LIKE %<value>%
    #[arg(long = "has-topic")]
    pub has_topic: Option<String>,
    /// Raw FilterNode JSON; AND-merged with shortcuts.
    #[arg(long)]
    pub filter: Option<String>,
    /// Natural-language semantic search. Requires the embedding service —
    /// LIBRARIAN_EMBED_MODEL, or CODESCOUT_EMBEDDING_MODEL as a fallback.
    #[arg(long)]
    pub semantic: Option<String>,
    /// project|repo|umbrella|all
    #[arg(long, default_value = "project")]
    pub scope: String,
    /// Include archived/superseded by default.
    #[arg(long = "include-archived")]
    pub include_archived: bool,
    /// Filter to augmented (true) or non-augmented (false) artifacts.
    #[arg(long)]
    pub augmented: Option<bool>,
    /// Max results to return.
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
    /// Pagination offset.
    #[arg(long, default_value_t = 0)]
    pub offset: usize,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl FindArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

/// Compile shortcuts + raw --filter into a single FilterNode `Value`.
///
/// A composite raw `--filter` (e.g. `{"and":[...]}`) is pushed in as a single
/// leaf alongside any shortcut leaves; the result keeps the nested structure
/// rather than flattening. `FilterNode::compile_sql` handles nested `and`
/// correctly, so this is by design — do not "fix" by flattening.
pub(crate) fn compile_filter(args: &FindArgs) -> Result<Option<Value>> {
    let mut leaves: Vec<Value> = Vec::new();
    if let Some(k) = &args.kind {
        leaves.push(json!({"kind": {"eq": k}}));
    }
    if let Some(s) = &args.status {
        leaves.push(json!({"status": {"eq": s}}));
    }
    if let Some(o) = &args.owner {
        leaves.push(json!({"owners": {"contains": o}}));
    }
    if let Some(t) = &args.has_topic {
        leaves.push(json!({"topic": {"contains": t}}));
    }
    for tag in &args.tag {
        leaves.push(json!({"tags": {"contains": tag}}));
    }
    if let Some(raw) = &args.filter {
        let parsed: Value = serde_json::from_str(raw)
            .with_context(|| format!("--filter is not valid JSON: {raw}"))?;
        leaves.push(parsed);
    }
    Ok(match leaves.len() {
        0 => None,
        1 => Some(leaves.pop().unwrap()),
        _ => Some(json!({"and": leaves})),
    })
}

pub async fn dispatch(verb: Verb) -> Result<()> {
    match verb {
        Verb::Find(args) => run_find(args).await,
        Verb::Get(args) => run_get(args).await,
        Verb::Graph(args) => run_graph(args).await,
        Verb::StateAt(args) => run_state_at(args).await,
        Verb::Create(args) => run_create(args).await,
        Verb::Update(args) => run_update(args).await,
        Verb::Move(args) => run_move(args).await,
        Verb::Link(args) => run_link(args).await,
        Verb::Event { verb } => super::doc_event::dispatch(verb).await,
        Verb::Augment(args) => super::doc_augment::run(args).await,
        Verb::Refresh { verb } => super::doc_refresh::dispatch(verb).await,
    }
}

/// Pure: does `--semantic` need an embedder that isn't configured?
///
/// Split out of [`run_find`] so the wiring (does the pre-check actually consult
/// the same resolution `open_ctx` will use) is an ordinary unit test rather than
/// a full CLI subprocess spawn. `env.embed_model` already carries the
/// `LIBRARIAN_EMBED_MODEL`-falls-back-to-`CODESCOUT_EMBEDDING_MODEL` precedence
/// (see [`crate::librarian::LibrarianEnv`]) — this function adds nothing to that
/// resolution, it only asks the question `run_find` needs answered.
fn semantic_search_needs_an_embedder(
    semantic: &Option<String>,
    env: &crate::librarian::LibrarianEnv,
) -> bool {
    semantic.is_some() && env.embed_model.is_none()
}

pub(crate) async fn run_find(args: FindArgs) -> Result<()> {
    let common = args.common();

    let lib_env = crate::librarian::LibrarianEnv::from_env();
    if semantic_search_needs_an_embedder(&args.semantic, &lib_env) {
        return Err(anyhow!(
            "--semantic requires the embedding service. Set LIBRARIAN_EMBED_MODEL, \
             or CODESCOUT_EMBEDDING_MODEL (the librarian now falls back to it — see \
             docs/plans/2026-09-17-embedding-config-consolidation.md § Task 6), and \
             re-run."
        ));
    }

    let ctx = open_ctx(&common).await?;
    let v = through_the_door(&ctx, "find", build_find_tool_args(&args)?).await?;
    print_short_form(v, &common)
}

/// The MCP argument object of `doc find` (without `action`) for these flags.
fn build_find_tool_args(args: &FindArgs) -> Result<Value> {
    let mut tool_args = serde_json::Map::new();
    if let Some(f) = compile_filter(args)? {
        tool_args.insert("filter".into(), f);
    }
    if let Some(s) = &args.semantic {
        tool_args.insert("semantic".into(), Value::String(s.clone()));
    }
    tool_args.insert("scope".into(), Value::String(args.scope.clone()));
    tool_args.insert(
        "include_archived".into(),
        Value::Bool(args.include_archived),
    );
    if let Some(a) = args.augmented {
        tool_args.insert("augmented".into(), Value::Bool(a));
    }
    tool_args.insert("limit".into(), Value::Number(args.limit.into()));
    tool_args.insert("offset".into(), Value::Number(args.offset.into()));
    Ok(Value::Object(tool_args))
}

/// Run one `doc` action as the door runs it (`call doc`): the usage row (`_door.via` is
/// `doc-verb`), the write lock for a write, the audit verb `doc.<action>` and the door's guide all
/// come from [`crate::cli::call::run_recorded`]. `tool_args` is the argument object without
/// `action`.
async fn through_the_door(
    ctx: &crate::librarian::tools::ToolContext,
    action: &str,
    tool_args: Value,
) -> Result<Value> {
    crate::cli::call::run_recorded(ctx, "doc", door_input(action, tool_args), "doc-verb").await
}

/// The argument object of one `doc` call: `tool_args` with `action` inserted.
fn door_input(action: &str, tool_args: Value) -> Value {
    let mut input = tool_args;
    if let Some(object) = input.as_object_mut() {
        object.insert("action".into(), Value::String(action.to_string()));
    }
    input
}

/// Print the answer of a short-form verb: JSON when `--json` is given or stdout is not a terminal
/// ([`crate::cli::short_form_json`]), the table on a terminal.
fn print_short_form(v: Value, common: &CommonOpts) -> Result<()> {
    use std::io::IsTerminal;
    let stdout = std::io::stdout();
    let json = crate::cli::short_form_json(common.json, stdout.is_terminal());
    write_short_form(v, json, common.no_color, &mut stdout.lock())
}

/// Write the answer of a short-form verb. JSON keeps the door's `_guide` inside the object. The
/// table does not hold it: the guide prints after the table, after a blank line.
fn write_short_form<W: std::io::Write>(
    mut v: Value,
    json: bool,
    no_color: bool,
    w: &mut W,
) -> Result<()> {
    let opts = crate::cli::format::OutputOpts { json, no_color };
    if json {
        return crate::cli::format::write_value(&v, &opts, w);
    }
    let guide = v
        .as_object_mut()
        .and_then(|o| o.remove("_guide"))
        .and_then(|g| g.as_str().map(str::to_owned));
    crate::cli::format::write_value(&v, &opts, w)?;
    if let Some(guide) = guide {
        writeln!(w)?;
        writeln!(w, "{}", guide.trim_end())?;
    }
    Ok(())
}

#[derive(Debug, clap::Args)]
pub struct GetArgs {
    /// Artifact id.
    pub id: String,
    /// Include the full body.
    #[arg(long)]
    pub full: bool,
    /// Fetch a specific section by heading.
    #[arg(long)]
    pub heading: Option<String>,
    /// 1-indexed start of line slice.
    #[arg(long = "start-line")]
    pub start_line: Option<usize>,
    /// 1-indexed inclusive end of line slice.
    #[arg(long = "end-line")]
    pub end_line: Option<usize>,
    /// Include link edges in the response.
    #[arg(long = "include-links")]
    pub include_links: bool,
    /// Filter links by direction (in|out|both).
    #[arg(long = "links-direction")]
    pub links_direction: Option<String>,
    /// Filter links to this rel type.
    #[arg(long = "links-rel")]
    pub links_rel: Option<String>,
    /// Include observations in the response.
    #[arg(long = "include-observations")]
    pub include_observations: bool,
    /// Include events in the response.
    #[arg(long = "include-events")]
    pub include_events: bool,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl GetArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

pub(crate) async fn run_get(args: GetArgs) -> Result<()> {
    let common = args.common();
    let ctx = open_ctx(&common).await?;
    let v = through_the_door(&ctx, "get", build_get_tool_args(&args)).await?;
    print_short_form(v, &common)
}

/// The MCP argument object of `doc get` (without `action`) for these flags.
fn build_get_tool_args(args: &GetArgs) -> Value {
    let mut tool_args = serde_json::Map::new();
    tool_args.insert("id".into(), Value::String(args.id.clone()));
    tool_args.insert("full".into(), Value::Bool(args.full));
    if let Some(h) = &args.heading {
        tool_args.insert("heading".into(), Value::String(h.clone()));
    }
    if let Some(s) = args.start_line {
        tool_args.insert("start_line".into(), Value::Number(s.into()));
    }
    if let Some(e) = args.end_line {
        tool_args.insert("end_line".into(), Value::Number(e.into()));
    }
    if args.include_links {
        tool_args.insert("include_links".into(), Value::Bool(true));
    }
    if let Some(d) = &args.links_direction {
        tool_args.insert("links_direction".into(), Value::String(d.clone()));
    }
    if let Some(r) = &args.links_rel {
        tool_args.insert("links_rel".into(), Value::String(r.clone()));
    }
    if args.include_observations {
        tool_args.insert("include_observations".into(), Value::Bool(true));
    }
    if args.include_events {
        tool_args.insert("include_events".into(), Value::Bool(true));
    }
    Value::Object(tool_args)
}

#[derive(Debug, clap::Args)]
pub struct GraphArgs {
    /// Artifact id.
    pub id: String,
    /// BFS depth (1..=3).
    #[arg(long, default_value_t = 1)]
    pub depth: u8,
    /// Comma-separated list of rel types to include (e.g. "supersedes,implements").
    #[arg(long)]
    pub rels: Option<String>,
    /// Include event/source nodes via event edges.
    #[arg(long = "include-events")]
    pub include_events: bool,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl GraphArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

pub(crate) async fn run_graph(args: GraphArgs) -> Result<()> {
    if !(1..=3).contains(&args.depth) {
        return Err(anyhow!("--depth must be in 1..=3 (got {})", args.depth));
    }
    let common = args.common();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let mut tool_args = serde_json::Map::new();
    tool_args.insert("id".into(), Value::String(args.id.clone()));
    tool_args.insert("depth".into(), Value::Number(args.depth.into()));
    if let Some(r) = &args.rels {
        let list: Vec<Value> = r
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| Value::String(s.trim().to_string()))
            .collect();
        tool_args.insert("rels".into(), Value::Array(list));
    }
    if args.include_events {
        tool_args.insert("include_events".into(), Value::Bool(true));
    }
    let v = via_artifact(&ctx, "graph", Value::Object(tool_args)).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

#[derive(Debug, clap::Args)]
pub struct StateAtArgs {
    /// Artifact id.
    pub id: String,
    /// Git commit hash to time-travel to. Mutually exclusive with --timestamp.
    #[arg(long, conflicts_with = "timestamp")]
    pub commit: Option<String>,
    /// Unix epoch ms to time-travel to. Mutually exclusive with --commit.
    #[arg(long, conflicts_with = "commit")]
    pub timestamp: Option<i64>,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl StateAtArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

pub(crate) async fn run_state_at(args: StateAtArgs) -> Result<()> {
    if args.commit.is_none() && args.timestamp.is_none() {
        return Err(anyhow!(
            "state-at requires exactly one of --commit <sha> or --timestamp <ms>"
        ));
    }
    let common = args.common();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let mut tool_args = serde_json::Map::new();
    tool_args.insert("id".into(), Value::String(args.id.clone()));
    if let Some(c) = &args.commit {
        tool_args.insert("commit".into(), Value::String(c.clone()));
    }
    if let Some(t) = args.timestamp {
        tool_args.insert("timestamp".into(), Value::Number(t.into()));
    }
    let v = via_artifact(&ctx, "state_at", Value::Object(tool_args)).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

#[derive(Debug, clap::Args)]
pub struct CreateArgs {
    /// Artifact kind (e.g. spec, plan, tracker, adr).
    #[arg(long)]
    pub kind: String,
    /// Human-readable title.
    #[arg(long)]
    pub title: String,
    /// Relative path for the new file (e.g. docs/specs/foo.md).
    #[arg(long = "rel-path")]
    pub rel_path: String,
    /// Workspace root name (git repo basename); omit to infer from active project.
    #[arg(long)]
    pub repo: Option<String>,
    /// Initial status.
    #[arg(long)]
    pub status: Option<String>,
    /// Comma-separated owner list.
    #[arg(long)]
    pub owners: Option<String>,
    /// Comma-separated tag list.
    #[arg(long)]
    pub tags: Option<String>,
    /// Topic keyword for search.
    #[arg(long)]
    pub topic: Option<String>,
    /// Body content: `@<file>` reads from file, `-` reads stdin, else literal string.
    #[arg(long)]
    pub body: Option<String>,
    /// Persistent augmentation prompt (or `@<file>` / `-`).
    #[arg(long = "augment-prompt")]
    pub augment_prompt: Option<String>,
    /// Augmentation params JSON (`@<file>` / `-` / literal JSON string).
    #[arg(long = "augment-params")]
    pub augment_params: Option<String>,
    /// Temporal scope tag written to frontmatter and the catalog (e.g.
    /// `2026-W25`, a date, or `dated_snapshot`). Filterable via `artifact find`.
    #[arg(long = "time-scope")]
    pub time_scope: Option<String>,
    /// Custom frontmatter keys as a JSON object (`@<file>`, `-`, or literal).
    ///
    /// Distinct from `--augment-params`, which seeds AUGMENTATION params.
    /// `extra` is plain YAML frontmatter — where `unverified:`, `opened:` and
    /// `entry_prefix` live.
    #[arg(long)]
    pub extra: Option<String>,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl CreateArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

/// Translate `CreateArgs` into the `artifact create` tool's JSON arguments.
///
/// Split out of [`run_create`] for the reason [`build_update_tool_args`] gives
/// on the update side, and this bug is that reason arriving twice: the CLI holds
/// its own clap struct and hand-marshals every field, so a field can exist on
/// the struct and never reach the tool. The failure is silent — the tool
/// defaults the missing key and reports `created` — and it is only testable if
/// the translation is reachable without a catalog.
/// See `docs/issues/archive/2026-08-30-cli-artifact-drops-time-scope-and-extra.md`.
fn build_create_tool_args(args: &CreateArgs) -> Result<Value> {
    let mut tool_args = serde_json::Map::new();
    tool_args.insert("kind".into(), Value::String(args.kind.clone()));
    tool_args.insert("title".into(), Value::String(args.title.clone()));
    tool_args.insert("rel_path".into(), Value::String(args.rel_path.clone()));
    if let Some(r) = &args.repo {
        tool_args.insert("repo".into(), Value::String(r.clone()));
    }
    if let Some(s) = &args.status {
        tool_args.insert("status".into(), Value::String(s.clone()));
    }
    if let Some(o) = &args.owners {
        let list: Vec<Value> = o
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| Value::String(s.trim().into()))
            .collect();
        tool_args.insert("owners".into(), Value::Array(list));
    }
    if let Some(t) = &args.tags {
        let list: Vec<Value> = t
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| Value::String(s.trim().into()))
            .collect();
        tool_args.insert("tags".into(), Value::Array(list));
    }
    if let Some(t) = &args.topic {
        tool_args.insert("topic".into(), Value::String(t.clone()));
    }
    if let Some(t) = &args.time_scope {
        tool_args.insert("time_scope".into(), Value::String(t.clone()));
    }
    if let Some(e) = &args.extra {
        let raw = crate::cli::read_at_or_stdin(e)?;
        let parsed: Value = serde_json::from_str(&raw).context("--extra is not valid JSON")?;
        tool_args.insert("extra".into(), parsed);
    }
    if let Some(b) = &args.body {
        tool_args.insert(
            "body".into(),
            Value::String(crate::cli::read_at_or_stdin(b)?),
        );
    } else {
        // Server requires a body field; default to empty when caller omits --body.
        tool_args.insert("body".into(), Value::String(String::new()));
    }
    if args.augment_prompt.is_some() || args.augment_params.is_some() {
        let mut aug = serde_json::Map::new();
        if let Some(p) = &args.augment_prompt {
            aug.insert(
                "prompt".into(),
                Value::String(crate::cli::read_at_or_stdin(p)?),
            );
        }
        if let Some(params) = &args.augment_params {
            let raw = crate::cli::read_at_or_stdin(params)?;
            let parsed: Value =
                serde_json::from_str(&raw).context("--augment-params is not valid JSON")?;
            aug.insert("params".into(), parsed);
        }
        tool_args.insert("augment".into(), Value::Object(aug));
    }
    Ok(Value::Object(tool_args))
}

/// Run `doc(action=<action>)` through the dispatcher the MCP tool and the door use, so the CLI
/// verbs get what only `Artifact::call` gives: a key in the `id` field (`resolve_doc_refs`), the
/// `doc.<action>` audit stamp (after the key resolves, so a refused key leaves no row), and the
/// path a write landed on (`name_the_target`). One operation, one path, from any door. `doc get`,
/// `find`, `create` and `update` reach the same dispatcher by the door's recorded path instead
/// ([`through_the_door`]), which adds the usage row, the write lock and the guide.
///
/// `Artifact::call` does no schema validation, so `input` must already have the shape its
/// action reads (the MCP shape: `event_create` takes `{id, event: {..}}`, `augment` takes
/// `{id, merge?, augment: {..}}`, `event_list` takes `id`). `action` is the MCP action name
/// (`event_create`, not `event-create`).
///
/// Neither records usage nor takes the write lock: a write verb keeps its own
/// `write_lock::take`, as before. `doctor`, `audit-doc-refs` and `backfill-chunks` are not doc
/// actions and do not come through here.
pub(crate) async fn via_artifact(
    ctx: &crate::librarian::tools::ToolContext,
    action: &str,
    mut input: Value,
) -> Result<Value> {
    use crate::librarian::tools::Tool;
    let obj = input
        .as_object_mut()
        .ok_or_else(|| anyhow!("internal: the input of doc(action={action}) is not an object"))?;
    obj.insert("action".into(), Value::String(action.to_string()));
    crate::librarian::tools::artifact::Artifact
        .call(ctx, input)
        .await
}

pub(crate) async fn run_create(args: CreateArgs) -> Result<()> {
    let common = args.common();
    let ctx = open_ctx(&common).await?;
    let v = through_the_door(&ctx, "create", build_create_tool_args(&args)?).await?;
    print_short_form(v, &common)
}

#[derive(Debug, clap::Args)]
pub struct UpdateArgs {
    /// Artifact id.
    pub id: String,
    /// New title.
    #[arg(long)]
    pub title: Option<String>,
    /// New status.
    #[arg(long)]
    pub status: Option<String>,
    /// Comma-separated owner list (replaces existing list).
    #[arg(long)]
    pub owners: Option<String>,
    /// Comma-separated tag list (replaces existing list).
    #[arg(long)]
    pub tags: Option<String>,
    /// New topic.
    #[arg(long)]
    pub topic: Option<String>,
    /// Body content: `@<file>`, `-`, or literal.
    #[arg(long)]
    pub body: Option<String>,
    /// RFC 7396 merge-patch on augmentation params (`@<file>`, `-`, or literal JSON).
    #[arg(long = "patch-params")]
    pub patch_params: Option<String>,
    /// Record a completed refresh cycle atomically.
    #[arg(long = "commit-refresh")]
    pub commit_refresh: bool,
    /// Bypass the body-shrink guard. Required when a body write would cut the
    /// file by more than 50% in EITHER bytes or lines. Use only when the
    /// shrinkage is intentional (e.g. archiving stale sections, full rewrite).
    ///
    /// Mirrors the MCP tool's `force` param — the guard refusal's hint names
    /// `force=true`, so the CLI has to offer the escape the hint promises.
    #[arg(long)]
    pub force: bool,
    /// Temporal scope tag written to frontmatter and the catalog (e.g.
    /// `2026-W25`, a date, or `dated_snapshot`). Filterable via `artifact find`.
    #[arg(long = "time-scope")]
    pub time_scope: Option<String>,
    /// Custom frontmatter keys as a JSON object (`@<file>`, `-`, or literal).
    ///
    /// Distinct from `--patch-params`, which merge-patches AUGMENTATION params.
    /// `extra` is plain YAML frontmatter — where `unverified:`, `closed:` and
    /// `entry_prefix` live. Each key is upserted; a `null` value deletes it.
    #[arg(long)]
    pub extra: Option<String>,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl UpdateArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

/// Translate `UpdateArgs` into the `artifact update` tool's JSON arguments.
///
/// Split out of [`run_update`] for the same reason [`compile_filter`] is split
/// out of [`run_find`]: the CLI holds its own clap struct and hand-marshals
/// every field, so a field can exist on the struct and never reach the tool.
/// That failure mode is silent — the tool defaults the missing key and reports
/// success — and it is only testable if the translation is reachable without a
/// catalog. See `docs/issues/archive/2026-08-30-cli-artifact-update-has-no-force-escape-for-the-shrink-guard.md`.
fn build_update_tool_args(args: &UpdateArgs) -> Result<Value> {
    let mut tool_args = serde_json::Map::new();
    tool_args.insert("id".into(), Value::String(args.id.clone()));

    let mut patch = serde_json::Map::new();
    if let Some(t) = &args.title {
        patch.insert("title".into(), Value::String(t.clone()));
    }
    if let Some(s) = &args.status {
        patch.insert("status".into(), Value::String(s.clone()));
    }
    if let Some(o) = &args.owners {
        let list: Vec<Value> = o
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| Value::String(s.trim().into()))
            .collect();
        patch.insert("owners".into(), Value::Array(list));
    }
    if let Some(t) = &args.tags {
        let list: Vec<Value> = t
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| Value::String(s.trim().into()))
            .collect();
        patch.insert("tags".into(), Value::Array(list));
    }
    if let Some(t) = &args.topic {
        patch.insert("topic".into(), Value::String(t.clone()));
    }
    if let Some(t) = &args.time_scope {
        patch.insert("time_scope".into(), Value::String(t.clone()));
    }
    if let Some(e) = &args.extra {
        let raw = crate::cli::read_at_or_stdin(e)?;
        let parsed: Value = serde_json::from_str(&raw).context("--extra is not valid JSON")?;
        patch.insert("extra".into(), parsed);
    }
    if let Some(b) = &args.body {
        patch.insert(
            "body".into(),
            Value::String(crate::cli::read_at_or_stdin(b)?),
        );
    }
    if let Some(pp) = &args.patch_params {
        let raw = crate::cli::read_at_or_stdin(pp)?;
        let parsed: Value =
            serde_json::from_str(&raw).context("--patch-params is not valid JSON")?;
        patch.insert("params".into(), parsed);
    }
    tool_args.insert("patch".into(), Value::Object(patch));
    if args.commit_refresh {
        tool_args.insert("commit_refresh".into(), Value::Bool(true));
    }
    if args.force {
        tool_args.insert("force".into(), Value::Bool(true));
    }
    Ok(Value::Object(tool_args))
}

pub(crate) async fn run_update(args: UpdateArgs) -> Result<()> {
    let common = args.common();
    let ctx = open_ctx(&common).await?;
    let v = through_the_door(&ctx, "update", build_update_tool_args(&args)?).await?;
    print_short_form(v, &common)
}

#[derive(Debug, clap::Args)]
pub struct MoveArgs {
    /// Artifact id.
    pub id: String,
    /// Destination path relative to repo root.
    #[arg(long = "new-rel-path")]
    pub new_rel_path: String,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl MoveArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

pub(crate) async fn run_move(args: MoveArgs) -> Result<()> {
    let common = args.common();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let tool_args = serde_json::json!({
        "id": args.id,
        "new_rel_path": args.new_rel_path,
    });
    let _lock = crate::cli::write_lock::take(&ctx, "doc move").await?;
    let v = move_call(&ctx, tool_args).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

/// The write itself, after the lock: `doc(action="move")` through the dispatcher
/// ([`via_artifact`]). A seam so a test can run it against an in-memory catalog (`run_move` opens
/// an on-disk one).
async fn move_call(ctx: &crate::librarian::tools::ToolContext, tool_args: Value) -> Result<Value> {
    via_artifact(ctx, "move", tool_args).await
}

#[derive(Debug, clap::Args)]
pub struct LinkArgs {
    /// Source artifact id.
    #[arg(long)]
    pub src: String,
    /// Destination artifact id.
    #[arg(long)]
    pub dst: String,
    /// Relation type (e.g. supersedes, implements, child).
    #[arg(long)]
    pub rel: String,
    #[command(flatten)]
    pub common: CommonOpts,
}

impl LinkArgs {
    pub fn common(&self) -> CommonOpts {
        self.common.clone()
    }
}

pub(crate) async fn run_link(args: LinkArgs) -> Result<()> {
    let common = args.common();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let tool_args = serde_json::json!({
        "src_id": args.src,
        "dst_id": args.dst,
        "rel": args.rel,
    });
    let _lock = crate::cli::write_lock::take(&ctx, "doc link").await?;
    let v = link_call(&ctx, tool_args).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

/// The write itself, after the lock: `doc(action="link")` through the dispatcher
/// ([`via_artifact`]). A seam so a test can run it against an in-memory catalog (`run_link` opens
/// an on-disk one).
async fn link_call(ctx: &crate::librarian::tools::ToolContext, tool_args: Value) -> Result<Value> {
    via_artifact(ctx, "link", tool_args).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // The CLI verbs go through `Artifact::call` (`src/librarian/tools/artifact.rs`): `get`,
    // `find`, `create` and `update` by `through_the_door` (the door's recorded path), the others by
    // `via_artifact`. It stamps `doc.<action>` into `audit_ctx` before dispatch (and after
    // `resolve_doc_refs`, so a refused key leaves no stamp). A CLI write recorded with a NULL verb
    // would be the same operation under no name from the CLI and `doc.create` from the MCP tool
    // and the door. The exact VALUE is the assertion, not non-nullness: it must equal what
    // `Artifact::call` stamps for the action.
    // `docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md`
    //
    // The id of each call is 16-hex, so `resolve_doc_refs` returns it without a catalog lookup (any
    // other text is a key, needs an active project, and a refused one leaves no stamp). The target
    // does not need to exist: the stamp lands at dispatch, before the tool looks anything up, so a
    // failure below it does not hide the bug.
    fn audit_ctx_verb(ctx: &crate::librarian::tools::ToolContext) -> Option<String> {
        ctx.catalog
            .lock()
            .conn
            .query_row("SELECT verb FROM audit_ctx", [], |r| r.get(0))
            .unwrap()
    }

    fn mk_ctx() -> crate::librarian::tools::ToolContext {
        let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
        crate::librarian::tools::TestToolContextBuilder::new(cat).build()
    }
    /// A context over an in-memory catalog that has a project (a write verb takes the project's
    /// write lock, which needs one). The directory lives as long as the returned guard.
    fn mk_project_ctx() -> (tempfile::TempDir, crate::librarian::tools::ToolContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path: root.clone(),
            git_root: root,
            main_root: None,
            umbrella: None,
        });
        let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
        let ctx = crate::librarian::tools::TestToolContextBuilder::new(cat)
            .with_current_project(project)
            .build();
        (dir, ctx)
    }

    #[test]
    fn short_form_json_table() {
        use crate::cli::short_form_json;
        assert!(short_form_json(false, false), "a pipe gets JSON");
        assert!(!short_form_json(false, true), "a terminal gets the table");
        assert!(short_form_json(true, true), "--json on a terminal");
        assert!(short_form_json(true, false), "--json on a pipe");
    }

    fn get_args(id: &str) -> GetArgs {
        GetArgs {
            id: id.into(),
            full: false,
            heading: None,
            start_line: None,
            end_line: None,
            include_links: false,
            links_direction: None,
            links_rel: None,
            include_observations: false,
            include_events: false,
            common: CommonOpts::default(),
        }
    }

    #[test]
    fn build_get_tool_args_carries_every_flag() {
        let mut a = get_args("abc");
        // The always-present keys, and nothing else, for a bare get.
        assert_eq!(build_get_tool_args(&a), json!({"id": "abc", "full": false}));
        a.full = true;
        a.heading = Some("## A".into());
        a.start_line = Some(3);
        a.end_line = Some(9);
        a.include_links = true;
        a.links_direction = Some("out".into());
        a.links_rel = Some("supersedes".into());
        a.include_observations = true;
        a.include_events = true;
        assert_eq!(
            build_get_tool_args(&a),
            json!({
                "id": "abc", "full": true, "heading": "## A", "start_line": 3, "end_line": 9,
                "include_links": true, "links_direction": "out", "links_rel": "supersedes",
                "include_observations": true, "include_events": true
            })
        );
    }

    #[test]
    fn build_find_tool_args_matches_the_old_translation() {
        let mut a = args_with_tag(&["goal"]);
        a.kind = Some("spec".into());
        a.semantic = Some("why".into());
        a.augmented = Some(true);
        a.include_archived = true;
        a.limit = 7;
        a.offset = 2;
        let v = build_find_tool_args(&a).unwrap();
        assert_eq!(
            v,
            json!({
                "filter": compile_filter(&a).unwrap().unwrap(),
                "semantic": "why",
                "scope": "project",
                "include_archived": true,
                "augmented": true,
                "limit": 7,
                "offset": 2
            })
        );
        let bare = build_find_tool_args(&args_with_tag(&[])).unwrap();
        assert_eq!(
            bare,
            json!({"scope": "project", "include_archived": false, "limit": 50, "offset": 0})
        );
    }

    fn table_answer() -> Value {
        json!({"items": [], "total": 0, "_guide": "GUIDE TEXT for the shape"})
    }

    #[test]
    fn write_short_form_prints_the_guide_after_the_table() {
        let mut out = Vec::new();
        write_short_form(table_answer(), false, true, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.ends_with("GUIDE TEXT for the shape\n"), "{text}");
        let (before, _) = text.split_once("GUIDE TEXT").unwrap();
        assert!(!before.contains("_guide"), "no key text before it: {text}");
        assert!(before.ends_with("\n\n"), "a blank line first: {text:?}");
    }

    #[test]
    fn write_short_form_json_keeps_the_guide_in_the_object() {
        let mut out = Vec::new();
        write_short_form(table_answer(), true, true, &mut out).unwrap();
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["_guide"], "GUIDE TEXT for the shape");
        assert_eq!(v["total"], 0);
    }

    #[test]
    fn write_short_form_without_a_guide_prints_only_the_table() {
        let mut out = Vec::new();
        write_short_form(json!({"items": [], "total": 0}), false, true, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.ends_with("\n\n"), "{text:?}");
    }

    /// [`through_the_door`] in a private state: no session id (the process's
    /// `CLAUDE_CODE_SESSION_ID` is not read) and a guide ledger under the scratch directory, so a
    /// test neither tags a row with the live session nor marks guide sections served for it. The
    /// scratch project has no `usage.db`, so no row is written at all.
    async fn private_door(
        dir: &tempfile::TempDir,
        ctx: &crate::librarian::tools::ToolContext,
        action: &str,
        tool_args: Value,
    ) -> Result<Value> {
        crate::cli::call::run_recorded_in(
            ctx,
            "doc",
            door_input(action, tool_args),
            "doc-verb",
            None,
            Some(dir.path().join("guide_hints")),
        )
        .await
    }

    #[tokio::test]
    async fn create_stamps_the_same_audit_verb_as_the_mcp_path() {
        let (dir, ctx) = mk_project_ctx();
        assert_eq!(audit_ctx_verb(&ctx), None, "control: nothing stamped yet");
        let _ = private_door(
            &dir,
            &ctx,
            "create",
            json!({"kind": "note", "title": "t", "rel_path": "docs/t.md", "body": ""}),
        )
        .await;
        assert_eq!(audit_ctx_verb(&ctx).as_deref(), Some("doc.create"));
    }

    #[tokio::test]
    async fn update_stamps_the_same_audit_verb_as_the_mcp_path() {
        let (dir, ctx) = mk_project_ctx();
        assert_eq!(audit_ctx_verb(&ctx), None, "control: nothing stamped yet");
        // A 16-hex id that names nothing: it is not a key, so the door does not refuse it before
        // the stamp (a refused key leaves no trace by design), and the update fails below it.
        let _ = private_door(
            &dir,
            &ctx,
            "update",
            json!({"id": "0123456789abcdef", "patch": {"status": "done"}}),
        )
        .await;
        assert_eq!(audit_ctx_verb(&ctx).as_deref(), Some("doc.update"));
    }

    #[tokio::test]
    async fn move_stamps_the_same_audit_verb_as_the_mcp_path() {
        let ctx = mk_ctx();
        assert_eq!(audit_ctx_verb(&ctx), None, "control: nothing stamped yet");
        let _ = move_call(
            &ctx,
            json!({"id": "0123456789abcdef", "new_rel_path": "docs/moved.md"}),
        )
        .await;
        assert_eq!(audit_ctx_verb(&ctx).as_deref(), Some("doc.move"));
    }

    #[tokio::test]
    async fn link_stamps_the_same_audit_verb_as_the_mcp_path() {
        let ctx = mk_ctx();
        assert_eq!(audit_ctx_verb(&ctx), None, "control: nothing stamped yet");
        let _ = link_call(
            &ctx,
            json!({"src_id": "0123456789abcdef", "dst_id": "fedcba9876543210", "rel": "supersedes"}),
        )
        .await;
        assert_eq!(audit_ctx_verb(&ctx).as_deref(), Some("doc.link"));
    }
    // The dispatcher stamps AFTER `resolve_doc_refs`, so a key it refuses leaves `audit_ctx`
    // untouched, as on the MCP path. The `mk_ctx` ctx has no active project, so every key is
    // refused ("no active project"). `update` runs by the door's recorded path, which takes the
    // write lock and so needs a project: its ctx has one, with no catalogued document, so the key
    // is refused there too. One call per verb that takes a key; the stamp is shared state, so
    // each starts from a fresh ctx.
    #[tokio::test]
    async fn a_refused_key_leaves_no_audit_stamp_on_the_cli() {
        let refused = |what: &'static str, out: Result<Value>, ctx: &_| {
            let err = out.expect_err(what);
            assert!(
                format!("{err:#}").contains("document key"),
                "{what}: the refusal is the resolver's; got: {err:#}"
            );
            assert_eq!(audit_ctx_verb(ctx), None, "{what}: a refused key stamped");
        };
        let (dir, ctx) = mk_project_ctx();
        let out = private_door(
            &dir,
            &ctx,
            "update",
            json!({"id": "conventions", "patch": {"status": "done"}}),
        )
        .await;
        let err = out.expect_err("update");
        assert!(
            format!("{err:#}").contains("has the key `conventions`"),
            "update: the refusal is the resolver's; got: {err:#}"
        );
        assert_eq!(audit_ctx_verb(&ctx), None, "update: a refused key stamped");
        let ctx = mk_ctx();
        let out = move_call(
            &ctx,
            json!({"id": "conventions", "new_rel_path": "docs/m.md"}),
        )
        .await;
        refused("move", out, &ctx);
        let ctx = mk_ctx();
        let out = link_call(
            &ctx,
            json!({"src_id": "0123456789abcdef", "dst_id": "[[conventions]]", "rel": "implements"}),
        )
        .await;
        refused("link dst", out, &ctx);
        let ctx = mk_ctx();
        let out = via_artifact(
            &ctx,
            "event_create",
            json!({"id": "conventions", "event": {"kind": "note", "payload": {}}}),
        )
        .await;
        refused("event_create", out, &ctx);
        let ctx = mk_ctx();
        let out = via_artifact(&ctx, "gather", json!({"id": "conventions"})).await;
        refused("gather", out, &ctx);
        let ctx = mk_ctx();
        let out = via_artifact(
            &ctx,
            "augment",
            json!({"id": "conventions", "augment": {"prompt": "p"}}),
        )
        .await;
        refused("augment", out, &ctx);
    }

    // `doc event list --id x`: text that is neither a 16-hex id nor a key is refused with the
    // dispatcher's own text, which names the field and says what is accepted.
    #[tokio::test]
    async fn input_that_is_neither_hex_nor_a_key_is_refused_with_the_resolve_text() {
        let ctx = mk_ctx();
        let err = via_artifact(&ctx, "event_list", json!({"id": "docs/x.md"}))
            .await
            .expect_err("a path is neither a key nor an id");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("`id`") && msg.contains("neither a document key nor a 16-hex id"),
            "got: {msg}"
        );
        assert_eq!(audit_ctx_verb(&ctx), None, "a refused input stamped");
    }

    // `via_artifact` is the CLI's one door to the dispatcher: an input that is not an object has
    // no `action` to carry, and says so rather than panicking.
    #[tokio::test]
    async fn via_artifact_refuses_an_input_that_is_not_an_object() {
        let ctx = mk_ctx();
        let err = via_artifact(&ctx, "get", json!("0123456789abcdef"))
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("not an object"));
    }

    // The actions are spelled as literals here and at each `via_artifact` call. Nothing else ties
    // them to `Artifact::call`'s action names, so a rename there (`move` → `mv`) would leave the
    // tests above green while the CLI and the MCP tool drifted apart (an unknown action fails
    // only when that verb runs). This asserts each action the CLI sends through the dispatcher
    // is one `doc` still accepts, read from the full callable schema enum `Artifact::call`
    // dispatches on (the MCP-advertised list is shorter: `graph`, `state_at`, `link`,
    // `event_list`, `augment` and `gather` are callable but not listed).
    #[test]
    fn every_action_the_cli_stamps_is_a_doc_action() {
        let callable = crate::librarian::tools::artifact::callable_actions();
        for action in [
            "find",
            "get",
            "graph",
            "state_at",
            "create",
            "update",
            "move",
            "link",
            "event_create",
            "event_list",
            "augment",
            "gather",
        ] {
            assert!(
                callable.iter().any(|a| a == action),
                "the CLI sends `doc(action={action})` but `doc` accepts no `{action}` action: {callable:?}"
            );
        }
    }

    fn args_with_tag(tags: &[&str]) -> FindArgs {
        FindArgs {
            kind: None,
            tag: tags.iter().map(|s| s.to_string()).collect(),
            status: None,
            owner: None,
            has_topic: None,
            filter: None,
            semantic: None,
            scope: "project".into(),
            include_archived: false,
            augmented: None,
            limit: 50,
            offset: 0,
            common: CommonOpts::default(),
        }
    }

    #[test]
    fn compile_filter_single_tag_yields_leaf() {
        let a = args_with_tag(&["goal"]);
        let f = compile_filter(&a).unwrap().unwrap();
        assert_eq!(f, json!({"tags": {"contains": "goal"}}));
    }

    #[test]
    fn no_semantic_arg_needs_no_embedder_regardless_of_env() {
        let env = crate::librarian::LibrarianEnv::default();
        assert!(!semantic_search_needs_an_embedder(&None, &env));
    }

    #[test]
    fn semantic_arg_with_no_embed_model_needs_an_embedder() {
        let env = crate::librarian::LibrarianEnv::default();
        assert!(semantic_search_needs_an_embedder(
            &Some("query".into()),
            &env
        ));
    }

    #[test]
    fn semantic_arg_is_satisfied_once_embed_model_is_resolved() {
        // Does not care WHICH source populated embed_model — LibrarianEnv's own
        // tests (src/librarian/mod.rs) cover the LIBRARIAN_EMBED_MODEL-vs-
        // CODESCOUT_EMBEDDING_MODEL precedence. This tests only the wiring: a
        // resolved field satisfies the check.
        let env = crate::librarian::LibrarianEnv {
            embed_model: Some("CodeRankEmbed".into()),
            ..Default::default()
        };
        assert!(!semantic_search_needs_an_embedder(
            &Some("query".into()),
            &env
        ));
    }

    #[test]
    fn compile_filter_two_tags_and_joined() {
        let a = args_with_tag(&["goal", "p1"]);
        let f = compile_filter(&a).unwrap().unwrap();
        assert_eq!(
            f,
            json!({"and": [
                {"tags": {"contains": "goal"}},
                {"tags": {"contains": "p1"}}
            ]})
        );
    }

    #[test]
    fn compile_filter_kind_status_tag_combined() {
        let mut a = args_with_tag(&["goal"]);
        a.kind = Some("tracker".into());
        a.status = Some("active".into());
        let f = compile_filter(&a).unwrap().unwrap();
        assert_eq!(
            f,
            json!({"and": [
                {"kind": {"eq": "tracker"}},
                {"status": {"eq": "active"}},
                {"tags": {"contains": "goal"}}
            ]})
        );
    }

    #[test]
    fn compile_filter_raw_filter_parses_and_joins() {
        let mut a = args_with_tag(&[]);
        a.filter = Some(r#"{"kind":{"eq":"spec"}}"#.into());
        let f = compile_filter(&a).unwrap().unwrap();
        assert_eq!(f, json!({"kind": {"eq": "spec"}}));
    }

    #[test]
    fn compile_filter_raw_filter_bad_json_errors() {
        let mut a = args_with_tag(&[]);
        a.filter = Some("{not json".into());
        let err = compile_filter(&a).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("--filter is not valid JSON"));
    }

    #[test]
    fn compile_filter_none_when_no_shortcuts_or_filter() {
        let a = args_with_tag(&[]);
        assert!(compile_filter(&a).unwrap().is_none());
    }

    #[test]
    fn get_args_common_carries_project_json_no_color() {
        let a = GetArgs {
            id: "abc".into(),
            full: false,
            heading: None,
            start_line: None,
            end_line: None,
            include_links: false,
            links_direction: None,
            links_rel: None,
            include_observations: false,
            include_events: false,
            common: CommonOpts {
                project: Some(std::path::PathBuf::from("/tmp/proj")),
                json: true,
                no_color: true,
            },
        };
        let c = a.common();
        assert_eq!(c.project, Some(std::path::PathBuf::from("/tmp/proj")));
        assert!(c.json);
        assert!(c.no_color);
    }

    #[tokio::test]
    async fn run_graph_rejects_depth_zero() {
        let args = GraphArgs {
            id: "abc".into(),
            depth: 0,
            rels: None,
            include_events: false,
            common: CommonOpts::default(),
        };
        let err = run_graph(args).await.unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("--depth must be in 1..=3"), "got: {msg}");
    }

    #[tokio::test]
    async fn run_state_at_rejects_missing_cutoff() {
        let args = StateAtArgs {
            id: "abc".into(),
            commit: None,
            timestamp: None,
            common: CommonOpts::default(),
        };
        let err = run_state_at(args).await.unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("--commit"), "got: {msg}");
        assert!(msg.contains("--timestamp"), "got: {msg}");
    }

    // --- `artifact update --force` ------------------------------------------
    //
    // The CLI keeps its own clap struct and hand-marshals each field into the
    // tool's JSON, so `--force` can break in two independent ways: the parser
    // can reject it, or the parser can accept it and the marshalling can drop
    // it. The second is the dangerous one — the tool defaults `force` to false
    // and still reports `updated: true`, so a dropped flag looks like a working
    // flag until a guard refusal contradicts it. One test per half.
    //
    // That `force: true` actually bypasses the guard is pinned tool-side by
    // `librarian::tools::update::tests::body_shrink_guard_allows_with_force`;
    // these close the CLI's half of the path.

    fn update_args(id: &str) -> UpdateArgs {
        UpdateArgs {
            id: id.into(),
            title: None,
            status: None,
            owners: None,
            tags: None,
            topic: None,
            body: None,
            patch_params: None,
            commit_refresh: false,
            force: false,
            time_scope: None,
            extra: None,
            common: CommonOpts::default(),
        }
    }

    fn create_args() -> CreateArgs {
        CreateArgs {
            kind: "bug".into(),
            title: "T".into(),
            rel_path: "docs/issues/x.md".into(),
            repo: None,
            status: None,
            owners: None,
            tags: None,
            topic: None,
            body: None,
            augment_prompt: None,
            augment_params: None,
            time_scope: None,
            extra: None,
            common: CommonOpts::default(),
        }
    }

    #[test]
    fn update_parser_accepts_force_flag() {
        use clap::Parser;

        #[derive(Parser)]
        struct Wrap {
            #[command(flatten)]
            args: UpdateArgs,
        }

        let w = Wrap::try_parse_from(["codescout", "abc123", "--force"])
            .expect("`--force` must be a recognised argument");
        assert!(w.args.force);

        // The control: without the flag it stays off, so the assertion above is
        // about the flag and not about a field that is always true.
        let w = Wrap::try_parse_from(["codescout", "abc123"]).unwrap();
        assert!(!w.args.force);
    }

    #[test]
    fn update_force_flag_reaches_the_tool_args() {
        let mut a = update_args("abc123");
        a.force = true;
        let v = build_update_tool_args(&a).unwrap();
        assert_eq!(
            v.get("force"),
            Some(&Value::Bool(true)),
            "`--force` must be marshalled as a TOP-LEVEL key, sibling to `patch` \
             — the tool reads `a.force`, not `patch.force`; got: {v}"
        );
    }

    #[test]
    fn update_omits_force_when_unset() {
        let v = build_update_tool_args(&update_args("abc123")).unwrap();
        assert!(
            v.get("force").is_none(),
            "an unset `--force` must not be sent at all — marshalling it \
             unconditionally would disable the shrink guard for every CLI \
             update; got: {v}"
        );
    }

    // `--time-scope` / `--extra`, both subcommands.
    //
    // `docs/issues/archive/2026-08-30-cli-artifact-drops-time-scope-and-extra.md`. Same
    // two-independent-halves shape as `--force` above: the parser can reject the
    // flag, or accept it and the marshalling can drop it. The second half is the
    // one that bit — before this, neither flag existed at all, so a CLI caller
    // could not set either field and got no signal that they were unreachable.
    //
    // These matter more than their surface suggests: `extra` is where
    // `unverified:`, `opened:`, `closed:` and `entry_prefix` live, and
    // `get_guide("tracker-conventions")` builds its whole queryability argument
    // on those being reachable. A write path that drops them defeats the
    // convention at the moment of writing.

    #[test]
    fn update_parser_accepts_time_scope_and_extra() {
        use clap::Parser;

        #[derive(Parser)]
        struct Wrap {
            #[command(flatten)]
            args: UpdateArgs,
        }

        let w = Wrap::try_parse_from([
            "codescout",
            "abc123",
            "--time-scope",
            "2026-W25",
            "--extra",
            r#"{"unverified":"not re-checked since the rebuild"}"#,
        ])
        .expect("`--time-scope` and `--extra` must be recognised arguments");
        assert_eq!(w.args.time_scope.as_deref(), Some("2026-W25"));
        assert!(w.args.extra.is_some());

        // Control: absent flags stay None, so the assertions above are about the
        // flags rather than about fields that are always populated.
        let w = Wrap::try_parse_from(["codescout", "abc123"]).unwrap();
        assert!(w.args.time_scope.is_none() && w.args.extra.is_none());
    }

    #[test]
    fn update_time_scope_and_extra_reach_the_patch() {
        let mut a = update_args("abc123");
        a.time_scope = Some("2026-W25".into());
        a.extra = Some(r#"{"closed":"2026-08-30","legacy":null}"#.into());
        let v = build_update_tool_args(&a).unwrap();
        let patch = v.get("patch").expect("patch object");

        assert_eq!(
            patch.get("time_scope"),
            Some(&Value::String("2026-W25".into())),
            "`--time-scope` must land INSIDE `patch` — the tool reads \
             `patch.time_scope`, not a top-level key; got: {v}"
        );
        // Parsed as JSON, not passed through as a string: the tool expects an
        // object, and a string here would be accepted-and-wrong rather than
        // rejected. `null` must survive, because that is how `extra` deletes a key.
        assert_eq!(
            patch.get("extra"),
            Some(&serde_json::json!({"closed": "2026-08-30", "legacy": null})),
            "`--extra` must be parsed into an object with nulls preserved; got: {v}"
        );
    }

    #[test]
    fn update_omits_time_scope_and_extra_when_unset() {
        let v = build_update_tool_args(&update_args("abc123")).unwrap();
        let patch = v.get("patch").expect("patch object");
        assert!(
            patch.get("time_scope").is_none() && patch.get("extra").is_none(),
            "unset flags must not be sent at all — marshalling `extra` \
             unconditionally would send an empty object, and the tool upserts \
             every key it is given; got: {v}"
        );
    }

    #[test]
    fn update_rejects_extra_that_is_not_json() {
        let mut a = update_args("abc123");
        a.extra = Some("closed: 2026-08-30".into());
        let err = build_update_tool_args(&a)
            .expect_err("non-JSON `--extra` must fail loudly, not be dropped");
        assert!(
            err.to_string().contains("--extra"),
            "the error must name the flag the caller got wrong: {err}"
        );
    }

    #[test]
    fn create_parser_accepts_time_scope_and_extra() {
        use clap::Parser;

        #[derive(Parser)]
        struct Wrap {
            #[command(flatten)]
            args: CreateArgs,
        }

        let w = Wrap::try_parse_from([
            "codescout",
            "--kind",
            "bug",
            "--title",
            "T",
            "--rel-path",
            "docs/issues/x.md",
            "--time-scope",
            "dated_snapshot",
            "--extra",
            r#"{"opened":"2026-08-30"}"#,
        ])
        .expect("`--time-scope` and `--extra` must be recognised on create too");
        assert_eq!(w.args.time_scope.as_deref(), Some("dated_snapshot"));
        assert!(w.args.extra.is_some());
    }

    #[test]
    fn create_time_scope_and_extra_reach_the_tool_args() {
        let mut a = create_args();
        a.time_scope = Some("dated_snapshot".into());
        a.extra = Some(r#"{"opened":"2026-08-30","severity":"low"}"#.into());
        let v = build_create_tool_args(&a).unwrap();

        // Create takes both as TOP-LEVEL keys, unlike update which nests them in
        // `patch`. Asserting the level is the point: a value marshalled to the
        // wrong depth is silently defaulted by the tool, which is this bug.
        assert_eq!(
            v.get("time_scope"),
            Some(&Value::String("dated_snapshot".into())),
            "`--time-scope` must be a top-level key on create; got: {v}"
        );
        assert_eq!(
            v.get("extra"),
            Some(&serde_json::json!({"opened": "2026-08-30", "severity": "low"})),
            "`--extra` must be a parsed top-level object on create; got: {v}"
        );
    }

    #[test]
    fn create_omits_time_scope_and_extra_when_unset() {
        let v = build_create_tool_args(&create_args()).unwrap();
        assert!(
            v.get("time_scope").is_none() && v.get("extra").is_none(),
            "unset flags must not be sent at all; got: {v}"
        );
    }

    #[test]
    fn create_still_marshals_every_pre_existing_field() {
        // Characterization guard for the `build_create_tool_args` extraction.
        // The refactor moved ~60 lines out of `run_create`; this pins that the
        // move was behaviour-preserving rather than merely compiling, which is
        // the failure mode the extraction exists to make testable in the first
        // place.
        let mut a = create_args();
        a.repo = Some("codescout".into());
        a.status = Some("open".into());
        a.owners = Some("marius, other".into());
        a.tags = Some("cli, librarian".into());
        a.topic = Some("parity".into());
        a.augment_prompt = Some("keep it current".into());

        let v = build_create_tool_args(&a).unwrap();
        assert_eq!(v.get("kind"), Some(&Value::String("bug".into())));
        assert_eq!(v.get("title"), Some(&Value::String("T".into())));
        assert_eq!(
            v.get("rel_path"),
            Some(&Value::String("docs/issues/x.md".into()))
        );
        assert_eq!(v.get("repo"), Some(&Value::String("codescout".into())));
        assert_eq!(v.get("status"), Some(&Value::String("open".into())));
        // Comma-split with surrounding whitespace trimmed.
        assert_eq!(
            v.get("owners"),
            Some(&serde_json::json!(["marius", "other"]))
        );
        assert_eq!(
            v.get("tags"),
            Some(&serde_json::json!(["cli", "librarian"]))
        );
        assert_eq!(v.get("topic"), Some(&Value::String("parity".into())));
        // Body is defaulted to empty rather than omitted — the server requires it.
        assert_eq!(v.get("body"), Some(&Value::String(String::new())));
        assert_eq!(
            v.get("augment").and_then(|a| a.get("prompt")),
            Some(&Value::String("keep it current".into())),
            "augment.prompt must survive the extraction; got: {v}"
        );
    }
}
