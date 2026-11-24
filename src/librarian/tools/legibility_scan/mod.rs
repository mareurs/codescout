//! `librarian(action="legibility_scan")` — runs the Phase-2a legibility engine and
//! reconciles the `docs/trackers/legibility-backlog.md` augmented artifact.
//! Phase 2b of docs/superpowers/specs/2026-06-13-dzo-friction-probes-design.md.

use crate::librarian::tools::{LibrarianRecoverableError, ToolContext};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::legibility::{Candidate, Defect, Friction, Tier};
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct LegibilityScanArgs {
    /// true (default) = reconcile the backlog tracker; false = dry-run JSON only.
    #[serde(default = "default_true")]
    pub write: bool,
    /// Cap candidates returned/written.
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let args: LegibilityScanArgs = serde_json::from_value(args).map_err(|e| {
        LibrarianRecoverableError::with_hint(
            format!("legibility_scan: bad args: {e}"),
            "see librarian(action=\"legibility_scan\") input schema",
        )
    })?;
    let repo_root = ctx
        .current_project
        .as_ref()
        .ok_or_else(|| {
            LibrarianRecoverableError::new("legibility_scan: no active project; activate one first")
        })?
        .abs_path
        .clone();
    // Formerly a separate `project` param that re-scoped ONLY the recorder lane's
    // `project_root` filter, leaving the index lane / git head / backlog tracker tied
    // to the active project (`repo_root`) regardless — a split that was never fully
    // wired (dzo-legibility-session-log F-10: `project=` alone silently returned
    // empty candidates because the symbol-index lane ignored it) and had zero real
    // calls across 181,765 recorded uses. The framework's own `workspace=` pin
    // already redirects `repo_root` correctly for EVERY lane (see
    // `LibrarianAdapter::call`'s `active_root` resolution), so `project_root` just
    // follows `repo_root` now — no separate knob, no lane split.
    let project_root = repo_root.to_string_lossy().into_owned();

    // Index lane — parse ONCE, keep `files` for auto-close re-measurement.
    let files = crate::legibility::parse_project(&repo_root);
    let mut structural = crate::legibility::over_budget_bodies(&files);
    structural.extend(crate::legibility::un_mappable_files(&files));

    // Recorder lane — open_db creates an empty db if absent (graceful degrade).
    let conn = crate::usage::db::open_db(&repo_root)?;
    let friction = crate::legibility::recorder_lane(&conn, &project_root).unwrap_or_default();

    let candidates = crate::legibility::score_and_rank(structural, &friction);
    let grouped = group_by_key(candidates);

    if !args.write {
        // `limit` caps the OUTPUT head only — dry-run path.
        let head: &[GroupedCandidate] = match args.limit {
            Some(n) => &grouped[..grouped.len().min(n)],
            None => &grouped,
        };
        let mut dry = build_dry_run(head);
        dry["total_candidates"] = json!(grouped.len());
        dry["truncated"] = json!(grouped.len() > head.len());
        return Ok(dry);
    }

    // NB: `reconcile` ALWAYS receives the full grouped set — never truncated by
    // `limit`. Truncating here would make below-the-cut candidates absent from the
    // current scan and wrongly auto-close them as "defect gone".
    let today = now_date();
    let (id, rel) = ensure_tracker(ctx).await?;
    let prior = load_backlog(ctx, &id).await?.unwrap_or_default();
    let new_rows = reconcile(&prior, &grouped, &files, &today);
    let n_open = new_rows.iter().filter(|r| r.status == "open").count() as u32;
    let n_closed = new_rows.iter().filter(|r| r.status == "closed").count();
    let n_retired = new_rows.iter().filter(|r| r.status == "retired").count();
    let backlog = BacklogParams {
        candidates: new_rows,
        scan_meta: ScanMeta {
            last_scan_at: Some(today.clone()),
            last_scan_commit: git_head(&repo_root),
            n_candidates: n_open,
            project_root,
        },
    };

    // Tracker-write failure must not fail the whole scan — return results + a note.
    if let Err(e) = write_backlog(ctx, &id, &backlog).await {
        tracing::warn!("legibility_scan: backlog write failed: {e:#}");
        return Ok(json!({
            "ok": true,
            "tracker_error": format!("{e:#}"),
            "open": n_open,
            "closed": n_closed,
            "retired": n_retired,
        }));
    }

    Ok(json!({
        "ok": true,
        "tracker_id": id,
        "tracker_path": rel,
        "open": n_open,
        "closed": n_closed,
        "retired": n_retired,
    }))
}

/// One backlog target after collapsing its per-defect `Candidate`s. `defects` holds
/// every structural defect on the target (defects-array, not a single dominant
/// defect). Friction is identical across same-key candidates (the recorder lane keys
/// by `name_path`), so it is taken from the first.
pub struct GroupedCandidate {
    pub key: String,
    pub rel_file: String,
    pub name_path: String,
    pub defects: Vec<Defect>,
    pub tier: Tier,
    pub tokens: usize,
    pub budget: usize,
    pub lines: u32,
    pub friction: Friction,
    pub score: u32,
}

/// Stable defect ordering for deterministic `defects` arrays.
fn defect_rank(d: Defect) -> u8 {
    match d {
        Defect::OverBudgetBody => 0,
        Defect::UnMappableFile => 1,
    }
}

/// Collapse per-defect candidates sharing a key into one target carrying all defects.
/// Output is sorted: tier asc, score desc, tokens desc, key asc.
pub fn group_by_key(cands: Vec<Candidate>) -> Vec<GroupedCandidate> {
    let mut map: BTreeMap<String, GroupedCandidate> = BTreeMap::new();
    for c in cands {
        let g = map
            .entry(c.key.clone())
            .or_insert_with(|| GroupedCandidate {
                key: c.key.clone(),
                rel_file: c.rel_file.clone(),
                name_path: c.name_path.clone(),
                defects: Vec::new(),
                tier: c.tier,
                tokens: 0,
                budget: c.budget,
                lines: c.lines,
                friction: c.friction.clone(),
                score: c.score,
            });
        if !g.defects.contains(&c.defect) {
            g.defects.push(c.defect);
        }
        g.tokens = g.tokens.max(c.tokens);
        g.lines = g.lines.max(c.lines);
    }
    let mut out: Vec<GroupedCandidate> = map.into_values().collect();
    for g in &mut out {
        g.defects.sort_by_key(|d| defect_rank(*d));
    }
    out.sort_by(|a, b| {
        a.tier
            .rank()
            .cmp(&b.tier.rank())
            .then(b.score.cmp(&a.score))
            .then(b.tokens.cmp(&a.tokens))
            .then(a.key.cmp(&b.key))
    });
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Measure {
    pub tokens: usize,
    pub budget: usize,
    pub lines: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cost {
    pub truncations: u32,
    pub edit_fails: u32,
    pub sessions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateRow {
    pub key: String,
    pub rel_file: String,
    pub name_path: String,
    pub defects: Vec<String>,
    pub tier: u8,
    /// `open`, `closed` (the defect was repaired, or the target is gone — see
    /// `closed_reason`) or `retired` (the detector that produced the row no longer
    /// exists, or its budget moved so the target stopped qualifying; nothing was
    /// repaired).
    pub status: String,
    pub measure: Measure,
    pub cost: Cost,
    pub score: u32,
    pub first_seen: String,
    pub before: Measure,
    pub after: Option<Measure>,
    pub closed_at: Option<String>,
    /// Why a non-open row left `open`: `refactored`, `symbol_gone` (both `closed`),
    /// `detector_removed` or `threshold_changed` (both `retired`). Absent on rows closed
    /// before the field existed, and a
    /// reader must treat absence as "unknown", never as "refactored".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_reason: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanMeta {
    pub last_scan_at: Option<String>,
    pub last_scan_commit: Option<String>,
    pub n_candidates: u32,
    pub project_root: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BacklogParams {
    pub candidates: Vec<CandidateRow>,
    pub scan_meta: ScanMeta,
}

fn defect_str(d: Defect) -> &'static str {
    match d {
        Defect::OverBudgetBody => "over_budget_body",
        Defect::UnMappableFile => "un_mappable_file",
    }
}
/// Every defect kind the current scan can emit. Keep in step with `Defect` and
/// `defect_str` (a new variant fails to compile in `defect_str`; list it here too).
const LIVE_DEFECTS: [Defect; 2] = [Defect::OverBudgetBody, Defect::UnMappableFile];

/// Is `s` a defect kind a scan can still produce? A persisted row may carry a kind whose
/// detector has since been deleted (`name_collision`, retired 2026-06-13).
fn is_live_defect(s: &str) -> bool {
    LIVE_DEFECTS.iter().any(|d| defect_str(*d) == s)
}

/// Reconcile the prior backlog with the current scan. Two passes:
/// 1. upsert every current candidate (update in place / insert new, preserving
///    `first_seen` and `before`; re-open a regressed closed or retired row);
/// 2. settle every prior `open` row whose key is absent from the current scan.
///    Absence alone proves nothing: a deleted detector empties `current` exactly as a
///    repair does, and so does a widened budget. So the row decides what the absence means —
///    - any defect kind no scan can emit any more -> `retired` / `detector_removed`, no
///      `after` delta (the detector is gone; nothing was repaired);
///    - every kind still live, the target re-measures, and it still exceeds the budget the
///      row was recorded against -> `retired` / `threshold_changed`, no `after` delta (the
///      budget moved; nothing was repaired);
///    - every kind still live and the target re-measures within that budget -> `closed` /
///      `refactored`, recording `after` and `closed_at`;
///    - every kind still live but the target no longer resolves (renamed, deleted)
///      -> `closed` / `symbol_gone`, no `after`.
///
/// Settled rows are retained for history.
pub fn reconcile(
    prior: &BacklogParams,
    current: &[GroupedCandidate],
    files: &[crate::legibility::FileSymbols],
    today: &str,
) -> Vec<CandidateRow> {
    use std::collections::HashSet;
    let current_keys: HashSet<&str> = current.iter().map(|c| c.key.as_str()).collect();
    let mut rows = prior.candidates.clone();

    for c in current {
        let measure = Measure {
            tokens: c.tokens,
            budget: c.budget,
            lines: c.lines,
        };
        let cost = Cost {
            truncations: c.friction.truncations,
            edit_fails: c.friction.code_class_edit_fails,
            sessions: c.friction.sessions,
        };
        let defects: Vec<String> = c
            .defects
            .iter()
            .map(|d| defect_str(*d).to_string())
            .collect();
        if let Some(row) = rows.iter_mut().find(|r| r.key == c.key) {
            row.defects = defects;
            row.tier = c.tier.rank();
            row.measure = measure;
            row.cost = cost;
            row.score = c.score;
            if row.status == "closed" || row.status == "retired" {
                row.status = "open".to_string(); // regression: defect returned
                row.after = None;
                row.closed_at = None;
                row.closed_reason = None;
            }
        } else {
            rows.push(CandidateRow {
                key: c.key.clone(),
                rel_file: c.rel_file.clone(),
                name_path: c.name_path.clone(),
                defects,
                tier: c.tier.rank(),
                status: "open".to_string(),
                measure: measure.clone(),
                cost,
                score: c.score,
                first_seen: today.to_string(),
                before: measure,
                after: None,
                closed_at: None,
                closed_reason: None,
                extra: serde_json::Map::new(),
            });
        }
    }

    for row in rows.iter_mut() {
        if row.status != "open" || current_keys.contains(row.key.as_str()) {
            continue;
        }
        row.closed_at = Some(today.to_string());
        if !row.defects.iter().all(|d| is_live_defect(d)) {
            row.status = "retired".to_string();
            row.closed_reason = Some("detector_removed".to_string());
            row.after = None;
            continue;
        }
        let measured = crate::legibility::measure_target(files, &row.rel_file, &row.name_path);
        if let Some((tokens, _)) = measured {
            if still_over_recorded_budget(tokens, row.measure.budget) {
                // The target still measures over the budget the row was flagged against,
                // so nothing was repaired: the budget moved (or the measure changed) and
                // the detector stopped flagging a body nobody touched. No `after` delta,
                // because there is no change to state.
                row.status = "retired".to_string();
                row.closed_reason = Some("threshold_changed".to_string());
                row.after = None;
                continue;
            }
        }
        row.status = "closed".to_string();
        row.after = measured.map(|(tokens, lines)| Measure {
            tokens,
            budget: crate::tools::MAX_INLINE_TOKENS,
            lines,
        });
        row.closed_reason = Some(
            if row.after.is_some() {
                "refactored"
            } else {
                "symbol_gone"
            }
            .to_string(),
        );
    }
    rows
}

/// Does a target that now measures `tokens` still exceed the budget its row was recorded
/// against? `row.measure.budget` is refreshed on every scan the row appears in, so it is the
/// budget of the last scan that flagged the target. The detectors flag a target only when its
/// measure is `> budget` (`over_budget_bodies`: `bytes > (MAX_INLINE_TOKENS + 1) * 4 - 1`, i.e.
/// `bytes / 4 > MAX_INLINE_TOKENS`; pinned by
/// `the_recorded_budget_comparison_matches_the_detectors_edge`), so `true` proves the target
/// would have been flagged under the old budget and its absence is not a repair. `false` is
/// not a proof of repair for an `un_mappable_file` row, whose byte measure `bytes / 4` cannot
/// express the `bytes > budget * 4` edge exactly; it errs toward reporting a repair there,
/// never toward calling a repair a budget change. A zero budget (a malformed row) proves
/// nothing.
fn still_over_recorded_budget(tokens: usize, recorded_budget: usize) -> bool {
    recorded_budget > 0 && tokens > recorded_budget
}

pub(crate) const TRACKER_REL_PATH: &str = "docs/trackers/legibility-backlog.md";

/// The backlog tracker's id and relative path: the `find` hit, or a tracker created now. A failed
/// `find` fails the scan (it is never read as "no tracker": `create` would then refuse an existing
/// file, or a scan of a missing row would start from an empty history). A hit that the old catalog
/// has no row for is refused naming `reindex`, because the scan writes the old catalog's
/// augmentation (E4a-R10).
async fn ensure_tracker(ctx: &ToolContext) -> Result<(String, String)> {
    let find_args = json!({
        "action": "find",
        "filter": { "rel_path": { "contains": TRACKER_REL_PATH } },
        "include_archived": true
    });
    let found = crate::librarian::tools::find::call(ctx, find_args).await?;
    if let Some(tracker) = tracker_of_hit(ctx, &found)? {
        return Ok(tracker);
    }
    let project_root = ctx
        .current_project
        .as_ref()
        .ok_or_else(|| LibrarianRecoverableError::new("legibility_scan: no active project"))?
        .abs_path
        .clone();
    std::fs::create_dir_all(project_root.join("docs/trackers"))?;
    let empty = serde_json::to_value(BacklogParams::default())?;
    let create_args = json!({
        "action": "create",
        "kind": "tracker",
        "title": "Legibility Backlog",
        "rel_path": TRACKER_REL_PATH,
        "tags": ["codescout", "legibility", "dzo"],
        "body": "## Backlog (auto-managed)\n\n_Pending first scan._\n\n---\n\n## Verdicts (Dzo-owned)\n\n_Per-key triage goes here — classify code-class vs tool-class, name the move, note human-cost. One `### <key>` section per target the Dzo picks up._\n",
        "augment": { "prompt": include_str!("./render_prompt.md"), "params": empty }
    });
    let created = crate::librarian::tools::create::call(ctx, create_args).await?;
    // The backlog's augmentation lives in the old catalog, so the scan needs the old id, which the
    // result names (or the path it gives yields, once the derived path leaves `id` out).
    let id =
        crate::librarian::tools::derived_read::old_id_of_item(ctx, &created)?.ok_or_else(|| {
            anyhow::anyhow!("artifact create returned neither an id nor a rel_path: {created}")
        })?;
    let augment_args = json!({
        "id": id,
        "prompt": include_str!("./render_prompt.md"),
        "params": serde_json::to_value(BacklogParams::default())?,
        "render_template": include_str!("./render_template.j2")
    });
    if let Err(e) = crate::librarian::tools::augment::call(ctx, augment_args).await {
        tracing::warn!("legibility_scan: failed to attach render_template: {e:#}");
    }
    Ok((id, TRACKER_REL_PATH.to_string()))
}

/// The backlog tracker the first item of a `find` answer names, as `(old id, TRACKER_REL_PATH)`, or
/// `None` when the answer has no item. The old id is the item's `id`, else the one the session
/// gives the document at the item's `rel_path` (E4c2-R4: the derived path leaves `id` out where a
/// key can address the document). A hit the old catalog has no row for gets one, at the item's own
/// `rel_path`, on a checkout whose rows are not kept, and is refused naming `reindex` on one that
/// keeps them ([`tracker_row`](crate::librarian::tools::tracker_row), E4a-R10, E6b-R25).
fn tracker_of_hit(ctx: &ToolContext, found: &Value) -> Result<Option<(String, String)>> {
    let Some(first) = found
        .get("items")
        .and_then(|x| x.as_array())
        .and_then(|items| items.first())
    else {
        return Ok(None);
    };
    let Some(id) = crate::librarian::tools::derived_read::old_id_of_item(ctx, first)? else {
        return Ok(None);
    };
    let id = crate::librarian::tools::tracker_row(ctx, &id, first, TRACKER_REL_PATH)?;
    Ok(Some((id, TRACKER_REL_PATH.to_string())))
}

/// The backlog's params, `None` when the tracker has no augmentation or its params do not parse.
/// A failed `get` is an error, never "no backlog": the scan would otherwise start from an empty
/// history and the write that follows would replace it.
async fn load_backlog(ctx: &ToolContext, id: &str) -> Result<Option<BacklogParams>> {
    let v = crate::librarian::tools::get::call(ctx, json!({ "action": "get", "id": id })).await?;
    let Some(params) = v.get("augmentation").and_then(|a| a.get("params")) else {
        return Ok(None);
    };
    Ok(serde_json::from_value::<BacklogParams>(params.clone()).ok())
}

/// Heading that separates the auto-rendered managed region from the Dzo's
/// hand-written verdicts. Everything from this heading to EOF is preserved
/// verbatim across every `write_backlog` render. Fixes F-8.
const VERDICTS_HEADING: &str = "## Verdicts";

/// Fallback used only when a backlog body somehow lacks a verdicts section
/// (e.g. a hand-edit removed it). The normal path preserves the live prose.
const DEFAULT_VERDICTS: &str = "## Verdicts (Dzo-owned)\n\n_Per-key triage goes here — classify code-class vs tool-class, name the move, note human-cost. One `### <key>` section per target the Dzo picks up._";

async fn write_backlog(ctx: &ToolContext, id: &str, params: &BacklogParams) -> Result<()> {
    let params_value = serde_json::to_value(params)?;
    let augment_args = json!({ "id": id, "merge": true, "params": params_value.clone() });
    crate::librarian::tools::augment::call(ctx, augment_args).await?;
    // F-8: project params onto the body's managed region (preserving the Dzo
    // verdicts prose). Best-effort — params is the source of truth, so a render
    // failure must warn, not fail the scan.
    if let Err(e) = render_managed_body(ctx, id, &params_value).await {
        tracing::warn!("legibility_scan: body render failed (params still updated): {e:#}");
    }
    Ok(())
}

/// Project `params` onto the managed region of the backlog body via the
/// attached `render_template`, preserving everything from `VERDICTS_HEADING`
/// onward. Fixes F-8: previously `params` updated but the body stayed stale,
/// forcing a manual re-render after every scan.
async fn render_managed_body(
    ctx: &ToolContext,
    id: &str,
    params: &serde_json::Value,
) -> Result<()> {
    let managed = render_managed(params)?;

    // A failed `get` fails the render, which `write_backlog` reports and leaves the body alone:
    // an empty body here would put the default text in place of the hand-written verdicts.
    let current =
        crate::librarian::tools::get::call(ctx, json!({ "action": "get", "id": id, "full": true }))
            .await?;
    let current_body = current
        .get("body")
        .and_then(|b| b.as_str())
        .unwrap_or_default();

    let verdicts = match current_body.find(VERDICTS_HEADING) {
        Some(i) => current_body[i..].trim_end().to_string(),
        None => DEFAULT_VERDICTS.to_string(),
    };

    let new_body = format!("{}\n\n---\n\n{}\n", managed.trim_end(), verdicts);

    crate::librarian::tools::update::call(
        ctx,
        json!({ "action": "update", "id": id, "force": true, "patch": { "body": new_body } }),
    )
    .await?;
    Ok(())
}

/// Render `params` through the compiled-in backlog template. The ONE place the managed
/// region is produced: [`render_managed_body`] writes it, and [`rendered_region_drift`]
/// (read by `doctor`'s `rendered_region_drift` check) re-derives it to compare against
/// what is on disk — so the writer and the detector cannot disagree about what "rendered
/// from these params" means.
pub(crate) fn render_managed(params: &serde_json::Value) -> Result<String> {
    crate::librarian::tools::render::render_params(include_str!("./render_template.j2"), params)
}

/// First line of the machine-rendered region (`render_template.j2` line 1).
const MANAGED_HEADING: &str = "## Backlog (auto-managed)";

/// The machine-rendered region of a backlog FILE: from [`MANAGED_HEADING`] up to the
/// `---` rule that precedes [`VERDICTS_HEADING`], trailing whitespace trimmed. `None`
/// when the file has no managed heading (hand-restructured — a different defect, which
/// this detector does not claim to see).
fn managed_region(file: &str) -> Option<&str> {
    let rest = &file[file.find(MANAGED_HEADING)?..];
    let region = &rest[..rest.find(VERDICTS_HEADING).unwrap_or(rest.len())];
    let region = region.trim_end();
    Some(region.strip_suffix("---").unwrap_or(region).trim_end())
}

/// The two figures the preamble states, `Scanned <date> · **<n> open**`, or `None`.
fn scan_summary(region: &str) -> Option<(String, String)> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"Scanned (\S+) · \*\*(\d+) open\*\*").expect("static regex")
    });
    let c = RE.captures(region)?;
    Some((c[1].to_string(), c[2].to_string()))
}

/// How a backlog file's committed managed region differs from what its catalog `params`
/// would render.
pub(crate) struct RegionDrift {
    /// `Scanned <date> · <n> open` as the FILE states it, or a placeholder when absent.
    pub file_says: String,
    /// The same, as RENDERING the current `params` states it.
    pub params_say: String,
}

/// Compare the PARAM-DERIVED content of the managed region of `file` (the backlog as read
/// from disk) against what `params` render to: the `Scanned <date> · <n> open` figures and
/// every table row (a line opening with ``| ` ``, i.e. a candidate keyed by its backticked
/// key). `Ok(None)` = they agree, or the file has no managed region to compare. Line-end
/// whitespace is ignored.
///
/// **The template's static text is deliberately NOT compared.** Preamble prose and section
/// headings are the same for every `params`, so a difference there says the TEMPLATE changed
/// since the file was written, never that the catalog is behind. Comparing whole regions
/// made every committed backlog read as params drift the moment `render_template.j2` was
/// reworded (4be94370), with advice — find another host's catalog — that was wrong for it.
/// The residual limit: a change to the layout of a ROW (a column added or reordered) still
/// differs on every row and is reported; the finding says so.
///
/// Two copies of one state — the body travels in git, `params` lives in a gitignored,
/// machine-local catalog — and nothing else compares them. Both are internally coherent
/// whichever is older, so this reports the DIVERGENCE and never says which side is newer:
/// from one host that is not knowable.
/// docs/issues/2026-09-21-augmentation-params-are-older-than-the-body-they-rendered.md
pub(crate) fn rendered_region_drift(
    file: &str,
    params: &serde_json::Value,
) -> Result<Option<RegionDrift>> {
    let Some(on_disk) = managed_region(file) else {
        return Ok(None);
    };
    let rendered = render_managed(params)?;
    let expected = rendered.trim_end();
    let param_derived = |region: &str| {
        let rows = region
            .lines()
            .map(str::trim_end)
            .filter(|l| l.starts_with("| `"))
            .map(str::to_string)
            .collect::<Vec<_>>();
        (scan_summary(region), rows)
    };
    if param_derived(on_disk) == param_derived(expected) {
        return Ok(None);
    }
    let show = |s: Option<(String, String)>| match s {
        Some((date, n)) => format!("Scanned {date} · {n} open"),
        None => "no `Scanned … open` preamble".to_string(),
    };
    Ok(Some(RegionDrift {
        file_says: show(scan_summary(on_disk)),
        params_say: show(scan_summary(expected)),
    }))
}

fn now_date() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// Resolve the full git HEAD SHA for a directory. Returns None if `root` is not
/// a git repo or HEAD is unborn (no commits yet).
///
/// Uses libgit2 (no subprocess): on the locked-down Windows VDI every
/// `CreateProcessW` is taxed by EDR injection, and a raw `git rev-parse HEAD`
/// with no timeout could hang. Mirrors the siblings `agent::resolve_head_sha`
/// (WIN-14) and `probe_has_git_remote`, which already open a libgit2 repo.
/// `Oid::to_string()` is the full 40-char hex, matching `git rev-parse HEAD`.
fn git_head(root: &std::path::Path) -> Option<String> {
    let repo = git2::Repository::open(root).ok()?;
    let head = repo.revparse_single("HEAD").ok()?;
    Some(head.id().to_string())
}

fn build_dry_run(grouped: &[GroupedCandidate]) -> Value {
    let rows: Vec<Value> = grouped
        .iter()
        .map(|c| {
            json!({
                "key": c.key,
                "defects": c.defects.iter().map(|d| defect_str(*d)).collect::<Vec<_>>(),
                "tier": c.tier.rank(),
                "tokens": c.tokens,
                "budget": c.budget,
                "lines": c.lines,
                "score": c.score,
                "cost": { "truncations": c.friction.truncations,
                          "edit_fails": c.friction.code_class_edit_fails,
                          "sessions": c.friction.sessions },
            })
        })
        .collect();
    json!({ "ok": true, "dry_run": true, "candidates": rows, "n": rows.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legibility::{Candidate, Defect, Friction, Tier};

    fn cand(key: &str, defect: Defect, tokens: usize, score: u32, fr: Friction) -> Candidate {
        Candidate {
            key: key.to_string(),
            rel_file: "src/lsp/manager.rs".to_string(),
            name_path: "LspManager/get_or_start".to_string(),
            defect,
            tier: if fr.is_empty() {
                Tier::Latent
            } else {
                Tier::BitingNow
            },
            tokens,
            budget: 2500,
            lines: 242,
            friction: fr,
            score,
        }
    }

    #[test]
    fn group_by_key_unions_defects_for_same_target() {
        let fr = Friction {
            truncations: 14,
            ..Default::default()
        };
        let k = "src/lsp/manager.rs::LspManager/get_or_start";
        let cands = vec![
            cand(k, Defect::OverBudgetBody, 4180, 42, fr.clone()),
            cand(k, Defect::UnMappableFile, 0, 42, fr.clone()),
        ];
        let grouped = group_by_key(cands);
        assert_eq!(grouped.len(), 1, "same key collapses to one row");
        let g = &grouped[0];
        assert_eq!(
            g.defects,
            vec![Defect::OverBudgetBody, Defect::UnMappableFile]
        );
        assert_eq!(g.tokens, 4180, "max structural magnitude across defects");
        assert_eq!(g.tier, Tier::BitingNow);
        assert_eq!(g.score, 42);
    }

    use crate::legibility::FileSymbols;
    use crate::lsp::symbols::{SymbolInfo, SymbolKind};

    fn grouped(key: &str, np: &str, tokens: usize, fr: Friction) -> GroupedCandidate {
        GroupedCandidate {
            key: key.to_string(),
            rel_file: "src/foo.rs".to_string(),
            name_path: np.to_string(),
            defects: vec![Defect::OverBudgetBody],
            tier: if fr.is_empty() {
                Tier::Latent
            } else {
                Tier::BitingNow
            },
            tokens,
            budget: 2500,
            lines: 242,
            friction: fr,
            score: 42,
        }
    }

    /// A parsed file where `Foo/big` is now a tiny (sub-budget) body, so
    /// measure_target returns an `after` measure below the budget.
    fn small_file() -> FileSymbols {
        let small = SymbolInfo {
            name: "big".to_string(),
            name_path: "Foo/big".to_string(),
            kind: SymbolKind::Method,
            file: std::path::PathBuf::from("x.rs"),
            start_line: 0,
            end_line: 3,
            range_start_line: None,
            start_col: 0,
            children: vec![],
            detail: None,
        };
        FileSymbols {
            rel_file: "src/foo.rs".to_string(),
            lines: (0..4).map(|_| "x".repeat(40)).collect(),
            symbols: vec![small],
        }
    }

    #[test]
    fn reconcile_opens_then_auto_closes_with_delta() {
        let key = "src/foo.rs::Foo/big";
        // scan 1: candidate over budget → open, before captured
        let g1 = grouped(
            key,
            "Foo/big",
            4180,
            Friction {
                truncations: 14,
                ..Default::default()
            },
        );
        let rows1 = reconcile(&BacklogParams::default(), &[g1], &[], "2026-06-13");
        assert_eq!(rows1.len(), 1);
        assert_eq!(rows1[0].status, "open");
        assert_eq!(rows1[0].before.tokens, 4180);
        assert!(rows1[0].after.is_none());

        // scan 2: refactored under budget → absent from current scan → auto-close
        let prior = BacklogParams {
            candidates: rows1,
            scan_meta: Default::default(),
        };
        let rows2 = reconcile(&prior, &[], &[small_file()], "2026-06-14");
        assert_eq!(rows2.len(), 1, "closed rows stay for history");
        assert_eq!(rows2[0].status, "closed");
        assert_eq!(rows2[0].closed_reason.as_deref(), Some("refactored"));
        assert_eq!(rows2[0].closed_at.as_deref(), Some("2026-06-14"));
        assert_eq!(rows2[0].before.tokens, 4180, "before preserved");
        let after = rows2[0].after.as_ref().expect("after delta recorded");
        assert!(after.tokens < 2500, "after is the now-sub-budget measure");
    }
    /// One open row for `Foo/big`, built through `reconcile` (so every field is a real
    /// one), then stamped with the given defect strings — the way a row written by an
    /// older detector roster looks in a persisted backlog.
    fn prior_with_defects(defects: &[&str]) -> BacklogParams {
        let g = grouped("src/foo.rs::Foo/big", "Foo/big", 4180, Friction::default());
        let mut rows = reconcile(&BacklogParams::default(), &[g], &[], "2026-06-13");
        rows[0].defects = defects.iter().map(|s| s.to_string()).collect();
        BacklogParams {
            candidates: rows,
            scan_meta: Default::default(),
        }
    }

    /// The claim of the fix: a removed detector and a repaired defect hand `reconcile`
    /// the byte-identical input (`current` empty, same re-measurable file), and the two
    /// must come out as different terminal states. Asserting a label alone would pass
    /// on a rule that stamped everything with it, so the two outcomes are compared.
    #[test]
    fn reconcile_tells_a_retired_detector_from_a_repaired_defect() {
        let files = [small_file()];

        // Detector gone: the row's only defect is a kind no scan can emit any more.
        let retired = reconcile(
            &prior_with_defects(&["name_collision"]),
            &[],
            &files,
            "2026-06-14",
        );
        assert_eq!(retired[0].status, "retired");
        assert_eq!(
            retired[0].closed_reason.as_deref(),
            Some("detector_removed")
        );
        assert!(
            retired[0].after.is_none(),
            "no before->after delta for a repair that never happened: {:?}",
            retired[0].after
        );

        // Positive twin: same absence, but the defect kind is live and the body re-measures
        // small -> a genuine repair, with its delta.
        let repaired = reconcile(
            &prior_with_defects(&["over_budget_body"]),
            &[],
            &files,
            "2026-06-14",
        );
        assert_eq!(repaired[0].status, "closed");
        assert_eq!(repaired[0].closed_reason.as_deref(), Some("refactored"));
        assert!(repaired[0].after.is_some(), "refactor records its delta");

        assert_ne!(
            retired[0].status, repaired[0].status,
            "the two causes must be distinguishable"
        );
    }

    /// A row with one retired kind among live ones is not a repair either: "every defect
    /// is still producible" is the precondition for reading absence as a repair.
    #[test]
    fn reconcile_retires_a_row_carrying_any_retired_defect_kind() {
        let rows = reconcile(
            &prior_with_defects(&["over_budget_body", "name_collision"]),
            &[],
            &[small_file()],
            "2026-06-14",
        );
        assert_eq!(rows[0].status, "retired");
        assert!(rows[0].after.is_none());
    }

    /// The other roster-independent cause: a live-detector row whose target no longer
    /// exists (renamed / deleted) cannot be re-measured, so it is not a "refactored" row
    /// either — and it keeps `status == "closed"` because the detector is not at fault.
    #[test]
    fn reconcile_closes_a_vanished_target_as_symbol_gone() {
        let rows = reconcile(
            &prior_with_defects(&["over_budget_body"]),
            &[],
            &[], // no parsed files: measure_target returns None
            "2026-06-14",
        );
        assert_eq!(rows[0].status, "closed");
        assert_eq!(rows[0].closed_reason.as_deref(), Some("symbol_gone"));
        assert!(rows[0].after.is_none());
        assert_eq!(rows[0].closed_at.as_deref(), Some("2026-06-14"));
    }
    /// The third cause of absence (docs/issues/2026-09-21-legibility-auto-close-...):
    /// the budget moved, so a body nobody touched stopped qualifying. `small_file()`'s
    /// `Foo/big` measures 40 tokens (163 bytes). A row recorded against a budget of 39
    /// is still over it, so its absence from `current` is not a repair; against 40 the
    /// body is within budget (the detector flags only `tokens > budget`), so it is.
    /// The boundary pair, not one side, is what pins the comparison to the detector's.
    #[test]
    fn reconcile_does_not_report_a_widened_threshold_as_a_repair() {
        let files = [small_file()];
        let tokens = crate::legibility::measure_target(&files, "src/foo.rs", "Foo/big")
            .expect("target resolves")
            .0;
        assert_eq!(tokens, 40, "fixture drifted; the boundary below assumes 40");

        let with_recorded_budget = |budget: usize| {
            let mut prior = prior_with_defects(&["over_budget_body"]);
            prior.candidates[0].measure.budget = budget;
            reconcile(&prior, &[], &files, "2026-06-14")
        };

        let widened = with_recorded_budget(tokens - 1);
        assert_eq!(widened[0].status, "retired");
        assert_eq!(
            widened[0].closed_reason.as_deref(),
            Some("threshold_changed")
        );
        assert!(
            widened[0].after.is_none(),
            "no before->after delta for a body that was not changed: {:?}",
            widened[0].after
        );
        assert_eq!(widened[0].closed_at.as_deref(), Some("2026-06-14"));

        let repaired = with_recorded_budget(tokens);
        assert_eq!(repaired[0].status, "closed");
        assert_eq!(repaired[0].closed_reason.as_deref(), Some("refactored"));
        assert!(repaired[0].after.is_some());
    }

    /// The comparison `reconcile` uses (`measured tokens > recorded budget`) is exactly the
    /// detector's predicate for a body, at the edge: the first body `over_budget_bodies`
    /// flags measures `MAX_INLINE_TOKENS + 1` tokens, and the last one it does not flag
    /// measures `MAX_INLINE_TOKENS`. Without this the rule above could drift off by one
    /// from the detector and mislabel a body sitting on the edge.
    #[test]
    fn the_recorded_budget_comparison_matches_the_detectors_edge() {
        let max = crate::tools::MAX_INLINE_TOKENS;
        let edge_len = crate::tools::INLINE_MAX_RESPONSE_LEN;
        for (len, flagged) in [(edge_len, false), (edge_len + 1, true)] {
            let mut file = small_file();
            file.lines = vec!["x".repeat(len)];
            file.symbols[0].start_line = 0;
            file.symbols[0].end_line = 0;
            let files = [file];
            let detected = !crate::legibility::over_budget_bodies(&files).is_empty();
            let tokens = crate::legibility::measure_target(&files, "src/foo.rs", "Foo/big")
                .expect("target resolves")
                .0;
            assert_eq!(detected, flagged, "detector verdict at {len} bytes");
            assert_eq!(
                tokens > max,
                flagged,
                "`tokens > budget` must agree with the detector at {len} bytes"
            );
        }
    }

    /// Both live kinds count as producible (positive control for the roster: a roster
    /// that rejected `un_mappable_file` would retire every file-level row).
    #[test]
    fn every_producible_defect_kind_is_live_and_a_removed_one_is_not() {
        for d in [Defect::OverBudgetBody, Defect::UnMappableFile] {
            assert!(is_live_defect(defect_str(d)), "{d:?} must be live");
        }
        assert!(!is_live_defect("name_collision"));
        assert!(!is_live_defect(""));
    }

    /// A closed or retired row whose candidate shows up in a later scan is open again
    /// and sheds its terminal reason.
    #[test]
    fn reconcile_reopens_a_regressed_row_and_clears_its_reason() {
        let key = "src/foo.rs::Foo/big";
        for (defects, want) in [
            (&["over_budget_body"][..], "closed"),
            (&["name_collision"][..], "retired"),
        ] {
            let ended = BacklogParams {
                candidates: reconcile(&prior_with_defects(defects), &[], &[small_file()], "d2"),
                scan_meta: Default::default(),
            };
            assert_eq!(ended.candidates[0].status, want);
            assert!(ended.candidates[0].closed_reason.is_some());

            let back = reconcile(
                &ended,
                &[grouped(key, "Foo/big", 4000, Friction::default())],
                &[],
                "d3",
            );
            assert_eq!(back[0].status, "open", "{want} row re-opens");
            assert!(back[0].closed_reason.is_none());
            assert!(back[0].closed_at.is_none());
            assert!(back[0].after.is_none());
            assert_eq!(back[0].defects, vec!["over_budget_body".to_string()]);
        }
    }

    /// Params written before `closed_reason` existed must still load, and must not grow
    /// a `closed_reason` key when written back (absence = "unknown", never "refactored").
    #[test]
    fn legacy_rows_without_closed_reason_load_and_round_trip_unchanged() {
        let legacy = json!({
            "key": "k", "rel_file": "f.rs", "name_path": "a/b",
            "defects": ["name_collision"], "tier": 2, "status": "closed",
            "measure": {"tokens": 0, "budget": 0, "lines": 0},
            "cost": {"truncations": 0, "edit_fails": 0, "sessions": 0},
            "score": 1, "first_seen": "2026-06-01",
            "before": {"tokens": 0, "budget": 0, "lines": 0},
            "after": null, "closed_at": "2026-06-13"
        });
        let row: CandidateRow = serde_json::from_value(legacy).unwrap();
        assert!(row.closed_reason.is_none());
        assert!(
            row.extra.is_empty(),
            "closed_reason must not leak into extra"
        );
        let back = serde_json::to_value(&row).unwrap();
        assert!(back.get("closed_reason").is_none());

        let with_reason = CandidateRow {
            closed_reason: Some("refactored".into()),
            ..row
        };
        let back = serde_json::to_value(&with_reason).unwrap();
        assert_eq!(back["closed_reason"], "refactored");
        let again: CandidateRow = serde_json::from_value(back).unwrap();
        assert_eq!(again.closed_reason.as_deref(), Some("refactored"));
    }

    /// The tracker body must not call a retired row "refactored". Sections are cut at
    /// their headings so a key appearing under the wrong one fails, not just a key
    /// appearing somewhere.
    #[test]
    fn render_files_retired_rows_outside_the_refactored_table() {
        let files = [small_file()];
        let mut cands = Vec::new();
        for (defects, key_tag) in [
            (&["over_budget_body"][..], "refactored"),
            (&["name_collision"][..], "retired"),
        ] {
            let mut p = prior_with_defects(defects);
            p.candidates[0].key = format!("k::{key_tag}");
            cands.extend(reconcile(&p, &[], &files, "2026-06-14"));
        }
        let mut gone = prior_with_defects(&["over_budget_body"]);
        gone.candidates[0].key = "k::symbol_gone".into();
        cands.extend(reconcile(&gone, &[], &[], "2026-06-14"));
        let mut legacy = prior_with_defects(&["name_collision"]);
        legacy.candidates[0].key = "k::legacy".into();
        legacy.candidates[0].status = "closed".into(); // pre-closed_reason row
        legacy.candidates[0].closed_at = Some("2026-06-13".into());
        cands.extend(legacy.candidates);

        let params = BacklogParams {
            candidates: cands,
            scan_meta: Default::default(),
        };
        let md = crate::librarian::tools::render::render_params(
            include_str!("./render_template.j2"),
            &serde_json::to_value(&params).unwrap(),
        )
        .unwrap();

        let section = |start: &str| -> String {
            let from = md
                .find(start)
                .unwrap_or_else(|| panic!("no `{start}` in:\n{md}"));
            let rest = &md[from + start.len()..];
            let to = rest.find("\n### ").unwrap_or(rest.len());
            rest[..to].to_string()
        };
        let refactored = section("### Closed (refactored");
        let gone_s = section("### Closed (target gone");
        let unknown = section("### Closed (reason not recorded");
        let retired = section("### Retired");

        assert!(refactored.contains("k::refactored"));
        assert!(!refactored.contains("k::retired"), "{refactored}");
        assert!(!refactored.contains("k::symbol_gone"), "{refactored}");
        assert!(!refactored.contains("k::legacy"), "{refactored}");
        assert!(gone_s.contains("k::symbol_gone"));
        assert!(unknown.contains("k::legacy"));
        assert!(!unknown.contains("k::retired"));
        assert!(retired.contains("k::retired"));
        assert!(!retired.contains("k::refactored"));
        // the "cleared" claim lives only in the refactored section
        assert!(!md.contains("defects cleared") || refactored.contains("defects cleared"));
    }

    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;
    use std::sync::Arc;
    use tempfile::TempDir;

    fn mk_smoke_ctx(root: std::path::PathBuf) -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(CurrentProject {
                abs_path: root.clone(),
                git_root: root,
                main_root: None,
                umbrella: None,
            }))
            .build()
    }

    #[tokio::test]
    async fn ensure_tracker_creates_backlog_artifact() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let (id, rel) = ensure_tracker(&ctx).await.unwrap();
        assert!(!id.is_empty());
        assert_eq!(rel, "docs/trackers/legibility-backlog.md");
        let prior = load_backlog(&ctx, &id).await.unwrap().unwrap_or_default();
        assert!(prior.candidates.is_empty());
    }
    /// A project whose `huge` body is over budget, so a scan opens one backlog row for it.
    fn huge_rs() -> String {
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        src
    }

    /// The backlog's params as the old catalog stores them (raw JSON text).
    fn stored_params(ctx: &ToolContext, id: &str) -> String {
        crate::librarian::catalog::augmentation::get(&ctx.catalog.lock(), id)
            .unwrap()
            .expect("the backlog has an augmentation")
            .params
    }

    /// C1 (E4a fix wave): a `get` or `find` that fails on the derived path is an error of the scan,
    /// never "no backlog yet". Before the fix `load_backlog` read the error as an empty backlog (and
    /// the write that followed replaced the candidates' history), `render_managed_body` read it as an
    /// empty body (and overwrote the hand-written verdicts with the default text), and
    /// `ensure_tracker` fell through to `create`, which refused with "path exists: <absolute path>".
    // mutation: `load_backlog` maps the `get` error to `Ok(None)`; `render_managed_body` maps it to an
    // empty body; `ensure_tracker` reads a failed `find` as no hit.
    #[tokio::test]
    async fn a_failed_derived_read_fails_the_scan_and_keeps_the_backlog() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{
            break_derived_index, derived_ctx, plain, BROKEN_INDEX_REFUSAL,
        };

        let (_tmp, root) = opted_in(&[("huge.rs", &huge_rs())]);
        let ctx = derived_ctx(plain(&root), &[]);
        let first = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = first["tracker_id"]
            .as_str()
            .expect("tracker_id")
            .to_string();
        let tracker = root.join(TRACKER_REL_PATH);
        let rendered = std::fs::read_to_string(&tracker).unwrap();
        let default_verdicts = &rendered[rendered.find(VERDICTS_HEADING).unwrap()..];
        let hand_written =
            "## Verdicts (Dzo-owned)\n\n### huge\n\nHand-written verdict: split it.\n";
        std::fs::write(&tracker, rendered.replace(default_verdicts, hand_written)).unwrap();
        let bytes = std::fs::read(&tracker).unwrap();
        let params = stored_params(&ctx, &id);
        assert!(
            params.contains("\"first_seen\""),
            "precondition: the backlog holds a candidate's history: {params}"
        );

        break_derived_index(&root);

        let params_value: Value = serde_json::from_str(&params).unwrap();
        let err = render_managed_body(&ctx, &id, &params_value)
            .await
            .expect_err("a failed get of the body must fail the render");
        assert!(err.to_string().contains(BROKEN_INDEX_REFUSAL), "{err:#}");
        assert_eq!(
            std::fs::read(&tracker).unwrap(),
            bytes,
            "the verdicts were overwritten"
        );

        let err = load_backlog(&ctx, &id)
            .await
            .expect_err("a failed get must not read as an empty backlog");
        assert!(err.to_string().contains(BROKEN_INDEX_REFUSAL), "{err:#}");

        let err = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .expect_err("the scan must fail");
        assert!(
            err.to_string().contains(BROKEN_INDEX_REFUSAL),
            "the scan must fail with the find's refusal, not fall through to create: {err:#}"
        );
        assert_eq!(std::fs::read(&tracker).unwrap(), bytes);
        assert_eq!(
            stored_params(&ctx, &id),
            params,
            "the params were rewritten"
        );
    }

    /// C1: a backlog that the derived index holds but the old catalog this scan writes does not (no
    /// reindex has run since it was committed) is refused naming `reindex` (E4a-R10: these flows
    /// write the old catalog) on a checkout whose rows are kept (a mixed umbrella's member). Before
    /// the fix the scan went on to an augment of an id with no row.
    // mutation: drop the old-row check in `ensure_tracker`.
    #[tokio::test]
    async fn a_backlog_the_old_catalog_lacks_is_refused_naming_reindex() {
        use crate::librarian::tools::testfixture::mixed_umbrella;

        let body =
            "---\nkind: tracker\ntitle: Legibility Backlog\n---\n## Backlog (auto-managed)\n";
        let (_tmp, root, ctx) = mixed_umbrella(&[(TRACKER_REL_PATH, body)]);
        assert!(
            crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: a checkout whose rows are kept"
        );
        let err = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .expect_err("the scan must be refused");
        let refusal = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("not a recoverable refusal: {err:#}"));
        assert!(refusal.message.contains("reindex"), "{}", refusal.message);
        assert!(
            refusal.message.contains(TRACKER_REL_PATH),
            "{}",
            refusal.message
        );
        assert_eq!(
            std::fs::read_to_string(root.join(TRACKER_REL_PATH)).unwrap(),
            body,
            "the committed backlog was written"
        );
    }

    /// E6b-R25: on a checkout whose old-catalog rows are not kept, the same backlog with no row is
    /// not refused: the scan makes its row through `ensure_old_row` (the hash of its path, the id
    /// the session gives it) and runs.
    // mutation: refuse in `tracker_row` whatever the upkeep rule says.
    #[tokio::test]
    async fn a_scan_on_a_stopped_checkout_rows_its_tracker_instead_of_refusing() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

        let body =
            "---\nkind: tracker\ntitle: Legibility Backlog\n---\n## Backlog (auto-managed)\n";
        let (_tmp, root) = opted_in(&[(TRACKER_REL_PATH, body)]);
        let ctx = derived_ctx(plain(&root), &[]);
        assert!(
            !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: a checkout whose rows are not kept"
        );
        let id = id_at(&root, TRACKER_REL_PATH);
        assert!(
            crate::librarian::catalog::artifact::get(&ctx.catalog.lock(), &id)
                .unwrap()
                .is_none()
        );

        let out = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap_or_else(|e| panic!("the scan must run: {e:#}"));

        assert_eq!(out["ok"], json!(true), "{out}");
        let row = crate::librarian::catalog::artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .expect("the backlog has its row");
        assert_eq!(row.abs_path, root.join(TRACKER_REL_PATH));
        assert!(!out.to_string().contains("reindex"), "{out}");
    }

    /// E6b final review I-2: in a monorepo subproject (the project below its git root) on a stopped
    /// checkout, the `find` hit is `sub/docs/trackers/legibility-backlog.md`, and its row is made
    /// for that path, never for `<git root>/docs/trackers/legibility-backlog.md` (the root
    /// project's backlog, here present and rowless too), whose row stays unmade.
    // mutation: `tracker_row` builds the row's facts from `TRACKER_REL_PATH` below the git root.
    #[tokio::test]
    async fn a_subproject_scan_on_a_stopped_checkout_rows_its_own_tracker() {
        use crate::librarian::current_project::CurrentProject;
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

        let body =
            "---\nkind: tracker\ntitle: Legibility Backlog\n---\n## Backlog (auto-managed)\n";
        let sub_rel = format!("sub/{TRACKER_REL_PATH}");
        let (_tmp, root) = opted_in(&[(sub_rel.as_str(), body), (TRACKER_REL_PATH, body)]);
        let project = CurrentProject {
            abs_path: root.join("sub"),
            ..plain(&root)
        };
        let ctx = derived_ctx(project, &[]);
        assert!(
            !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: a checkout whose rows are not kept"
        );
        let found = crate::librarian::tools::find::call(
            &ctx,
            json!({
                "action": "find",
                "filter": { "rel_path": { "contains": TRACKER_REL_PATH } },
                "include_archived": true
            }),
        )
        .await
        .unwrap();
        let hit = found["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["rel_path"] == json!(sub_rel))
            .unwrap_or_else(|| panic!("precondition: the subproject's backlog is a hit: {found}"))
            .clone();
        let answer = json!({ "items": [hit] });

        let (id, rel) = tracker_of_hit(&ctx, &answer)
            .unwrap()
            .expect("the hit names a tracker");

        assert_eq!(id, id_at(&root, &sub_rel), "the hit's own row");
        assert_eq!(rel, TRACKER_REL_PATH, "relative to the project root");
        let cat = ctx.catalog.lock();
        let row = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .expect("the subproject's backlog has its row");
        assert_eq!(row.abs_path, root.join(&sub_rel));
        assert!(
            crate::librarian::catalog::artifact::get(&cat, &id_at(&root, TRACKER_REL_PATH))
                .unwrap()
                .is_none(),
            "the root project's backlog gets no row"
        );
    }

    /// E4c-2: the derived path leaves `id` and `abs_path` out of a `find` item where a key can
    /// address the document. The backlog is still found: its old id is the one the session gives
    /// the document at the item's `rel_path`, and the answer is the one an item with an `id` gives.
    // mutation: `old_id_of_item` reads only the item's `id`.
    #[tokio::test]
    async fn legibility_scan_finds_its_tracker_from_an_item_without_id() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

        let (_tmp, root) = opted_in(&[]);
        let ctx = derived_ctx(plain(&root), &[]);
        let (created_id, created_rel) = ensure_tracker(&ctx).await.unwrap();
        assert_eq!(
            (created_id.as_str(), created_rel.as_str()),
            (id_at(&root, TRACKER_REL_PATH).as_str(), TRACKER_REL_PATH)
        );
        let found = crate::librarian::tools::find::call(
            &ctx,
            json!({
                "action": "find",
                "filter": { "rel_path": { "contains": TRACKER_REL_PATH } },
                "include_archived": true
            }),
        )
        .await
        .unwrap();
        assert!(
            found["items"][0].get("id").is_none() && found["items"][0].get("abs_path").is_none(),
            "precondition: the backlog's key is unique, so the derived item names it by key and \
             rel_path only (E4c2-R3): {found}"
        );
        // The shape of an item that keeps its id (a shared key, or the old catalog's item).
        let mut with_old_id = found.clone();
        with_old_id["items"][0]["id"] = json!(created_id);

        let with_id = tracker_of_hit(&ctx, &with_old_id).unwrap();
        let without_id = tracker_of_hit(&ctx, &found).unwrap();

        assert_eq!(
            with_id,
            Some((created_id.clone(), TRACKER_REL_PATH.to_string()))
        );
        assert_eq!(
            without_id, with_id,
            "the item's key and rel_path find it too"
        );
        assert_eq!(
            ensure_tracker(&ctx).await.unwrap(),
            (created_id, TRACKER_REL_PATH.to_string()),
            "the next scan finds the backlog it made"
        );
    }

    #[tokio::test]
    async fn scan_writes_ranked_backlog_for_a_real_over_budget_body() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        // a real over-budget function in the project
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        std::fs::write(tmp.path().join("huge.rs"), src).unwrap();
        // friction on the target
        std::fs::create_dir_all(tmp.path().join(".codescout")).unwrap();
        let conn = crate::usage::db::open_db(tmp.path()).unwrap();
        crate::usage::db::write_record(
            &conn,
            "symbols",
            1,
            "success",
            true,
            None,
            "cs",
            None,
            "s1",
            None,
            None,
            Some("ccs1"),
            Some("huge"),
            Some(3500),
            None,
            Some(&tmp.path().to_string_lossy()),
            None,
            None,
            Default::default(),
            None,
            Default::default(),
        )
        .unwrap();
        drop(conn);

        let out = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = out
            .get("tracker_id")
            .and_then(|x| x.as_str())
            .expect("tracker_id");
        let backlog = load_backlog(&ctx, id).await.unwrap().unwrap();
        assert!(
            backlog
                .candidates
                .iter()
                .any(|c| c.name_path.contains("huge") && c.status == "open"),
            "expected an open backlog row for huge: {:?}",
            backlog.candidates
        );
    }

    #[tokio::test]
    async fn missing_usage_db_still_runs_index_lane() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        std::fs::write(tmp.path().join("huge.rs"), src).unwrap();
        // NO usage.db rows written at all.
        let out = call(&ctx, json!({ "action": "legibility_scan", "write": false }))
            .await
            .unwrap();
        let cands = out.get("candidates").and_then(|c| c.as_array()).unwrap();
        // present as latent (tier 2 — structural defect, zero friction)
        assert!(
            cands
                .iter()
                .any(|c| c["tier"] == 2 && c["key"].as_str().unwrap().contains("huge")),
            "expected a latent (tier 2) candidate for huge: {cands:?}"
        );
    }

    #[tokio::test]
    async fn end_to_end_scan_creates_then_auto_closes_on_refactor() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let path = tmp.path().join("huge.rs");
        // scan 1: over budget
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        std::fs::write(&path, &src).unwrap();
        let out1 = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = out1["tracker_id"].as_str().unwrap().to_string();
        let b1 = load_backlog(&ctx, &id).await.unwrap().unwrap();
        assert!(
            b1.candidates
                .iter()
                .any(|c| c.name_path.contains("huge") && c.status == "open"),
            "scan 1 should open a candidate for huge: {:?}",
            b1.candidates
        );

        // scan 2: refactor under budget (tiny body) → auto-close
        std::fs::write(&path, "fn huge() {\n    let v = 1;\n}\n").unwrap();
        let _out2 = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let b2 = load_backlog(&ctx, &id).await.unwrap().unwrap();
        let row = b2
            .candidates
            .iter()
            .find(|c| c.name_path.contains("huge"))
            .unwrap();
        assert_eq!(row.status, "closed", "auto-closed after refactor");
        assert!(
            row.after.as_ref().map(|m| m.tokens < 2500).unwrap_or(false),
            "after-delta recorded below budget: {:?}",
            row.after
        );
        assert!(row.before.tokens > 2500, "before preserved");
    }

    #[tokio::test]
    async fn limit_does_not_auto_close_below_cut_candidates_on_write() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        // two over-budget functions of different sizes → deterministic ranking
        let big_fn = |n: usize, lines: usize| {
            let mut s = format!("fn huge{n}() {{\n");
            for i in 0..lines {
                s.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
            }
            s.push_str("}\n");
            s
        };
        std::fs::write(tmp.path().join("a.rs"), big_fn(1, 260)).unwrap();
        std::fs::write(tmp.path().join("b.rs"), big_fn(2, 210)).unwrap();

        // scan 1: no limit → both open
        let out1 = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = out1["tracker_id"].as_str().unwrap().to_string();
        let b1 = load_backlog(&ctx, &id).await.unwrap().unwrap();
        assert_eq!(
            b1.candidates.iter().filter(|c| c.status == "open").count(),
            2,
            "scan 1 should open both over-budget fns: {:?}",
            b1.candidates
        );

        // scan 2: limit=1 on the write path must NOT auto-close the below-cut
        // (still over-budget) candidate.
        call(
            &ctx,
            json!({ "action": "legibility_scan", "write": true, "limit": 1 }),
        )
        .await
        .unwrap();
        let b2 = load_backlog(&ctx, &id).await.unwrap().unwrap();
        assert_eq!(
            b2.candidates
                .iter()
                .filter(|c| c.status == "closed")
                .count(),
            0,
            "limit must not auto-close still-defective candidates: {:?}",
            b2.candidates
        );
        assert_eq!(
            b2.candidates.iter().filter(|c| c.status == "open").count(),
            2,
            "both candidates must remain open: {:?}",
            b2.candidates
        );
    }

    #[tokio::test]
    async fn scan_write_renders_body_and_preserves_verdicts() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        // one real over-budget body → at least one open row to render
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        std::fs::write(tmp.path().join("huge.rs"), &src).unwrap();

        let out = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = out["tracker_id"].as_str().unwrap().to_string();

        // Inject a hand-written verdict into the prose region, then re-scan.
        crate::librarian::tools::update::call(
            &ctx,
            json!({ "action": "update", "id": id, "force": true, "patch": { "body":
                "## Backlog (auto-managed)\n\n_stale managed region_\n\n---\n\n## Verdicts (Dzo-owned)\n\n### huge — keep me\nDzo says: do not lose this prose.\n" }}),
        )
        .await
        .unwrap();

        let _ = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();

        let got = crate::librarian::tools::get::call(
            &ctx,
            json!({ "action": "get", "id": id, "full": true }),
        )
        .await
        .unwrap();
        let body = got.get("body").and_then(|b| b.as_str()).unwrap();

        // managed region re-rendered from params: stale text gone, fresh row in
        assert!(
            body.contains("## Backlog (auto-managed)"),
            "managed header: {body}"
        );
        assert!(
            body.contains("huge") && body.contains("over_budget_body"),
            "rendered open row for huge: {body}"
        );
        assert!(
            !body.contains("_stale managed region_"),
            "stale managed region replaced: {body}"
        );
        // hand-written verdict prose preserved verbatim
        assert!(
            body.contains("### huge — keep me"),
            "verdict heading preserved: {body}"
        );
        assert!(
            body.contains("do not lose this prose"),
            "verdict body preserved: {body}"
        );
    }

    /// The writer's own output is the fixture, not a hand-typed body: the detector is only
    /// worth anything if it recognises what `write_backlog` really produces as "in step", and
    /// a hand-built file would let the two drift apart while this stayed green. Then the
    /// params are moved on to an older scan — the 2026-09-21 shape — and the check must fire
    /// and say what each side states.
    #[tokio::test]
    async fn rendered_region_drift_is_silent_after_a_real_write_and_fires_when_params_are_older() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        std::fs::write(tmp.path().join("huge.rs"), &src).unwrap();
        let out = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = out["tracker_id"].as_str().unwrap().to_string();

        let file = std::fs::read_to_string(tmp.path().join(TRACKER_REL_PATH)).unwrap();
        let params: serde_json::Value = {
            let cat = ctx.catalog.lock();
            let row = crate::librarian::catalog::augmentation::get(&cat, &id)
                .unwrap()
                .expect("backlog augmentation");
            serde_json::from_str(&row.params).unwrap()
        };
        assert!(
            rendered_region_drift(&file, &params).unwrap().is_none(),
            "a body the writer just rendered from these params must read as in step: {file}"
        );

        // Trailing whitespace is not drift (git and editors disagree about it).
        let padded = file.replace('\n', "  \n");
        assert!(rendered_region_drift(&padded, &params).unwrap().is_none());

        let mut older = params.clone();
        older["scan_meta"]["last_scan_at"] = json!("2026-06-15");
        older["scan_meta"]["n_candidates"] = json!(17);
        let drift = rendered_region_drift(&file, &older)
            .unwrap()
            .expect("params older than the body must be reported");
        assert_eq!(drift.params_say, "Scanned 2026-06-15 · 17 open");
        assert!(
            drift.file_says.starts_with("Scanned ") && drift.file_says != drift.params_say,
            "the file side must state its own scan, not the params': {}",
            drift.file_says
        );

        // A candidate row that differs while the preamble matches is still drift: the
        // comparison is of the whole region, not of the two figures it reports.
        let mut other_rows = params.clone();
        other_rows["candidates"] = json!([]);
        assert!(
            rendered_region_drift(&file, &other_rows).unwrap().is_some(),
            "same preamble, different rows, must still be reported"
        );

        // No managed heading = nothing to compare, not a finding.
        assert!(rendered_region_drift("# hand-written\n", &params)
            .unwrap()
            .is_none());
    }

    /// A change to the template's STATIC text (preamble prose, a section heading) is not a
    /// change to the catalog's params, and must not read as one. 4be94370 reworded two static
    /// lines of `render_template.j2`; every committed backlog then differed from the fresh
    /// render whatever the params were, and the check reported a defect whose advice (find
    /// another host's catalog) was wrong. The fixture is the writer's own output with those two
    /// static lines put back to their previous wording — what a file written before the template
    /// edit looks like.
    #[tokio::test]
    async fn rendered_region_drift_ignores_a_static_template_change_but_not_params_drift() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let mut src = String::from("fn huge() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = \"{}\";\n", "x".repeat(80)));
        }
        src.push_str("}\n");
        std::fs::write(tmp.path().join("huge.rs"), &src).unwrap();
        let out = call(&ctx, json!({ "action": "legibility_scan", "write": true }))
            .await
            .unwrap();
        let id = out["tracker_id"].as_str().unwrap().to_string();
        let file = std::fs::read_to_string(tmp.path().join(TRACKER_REL_PATH)).unwrap();
        let params: serde_json::Value = {
            let cat = ctx.catalog.lock();
            let row = crate::librarian::catalog::augmentation::get(&cat, &id)
                .unwrap()
                .unwrap();
            serde_json::from_str(&row.params).unwrap()
        };

        let old_preamble = "a row whose detector no longer exists is **retired**, not closed.";
        let new_preamble =
            "a row whose detector no longer exists, or whose budget moved so it stopped qualifying, is **retired**, not closed.";
        let old_heading = "### Retired (detector removed — nothing was repaired)";
        let new_heading =
            "### Retired (detector removed or threshold changed — nothing was repaired)";
        // Validity of the fixture: the current template really renders the new wording, so
        // putting the old one back is a real edit rather than a no-op replace.
        assert!(
            file.contains(new_preamble) && file.contains(new_heading),
            "{file}"
        );
        let older_template = file
            .replace(new_preamble, old_preamble)
            .replace(new_heading, old_heading);
        assert_ne!(older_template, file);

        assert!(
            rendered_region_drift(&older_template, &params)
                .unwrap()
                .is_none(),
            "static template wording is not params drift"
        );

        // And params drift is still caught when the file ALSO carries older template text:
        // the static-text tolerance must not blind the check.
        let mut older = params.clone();
        older["scan_meta"]["last_scan_at"] = json!("2026-06-15");
        older["scan_meta"]["n_candidates"] = json!(17);
        assert!(rendered_region_drift(&older_template, &older)
            .unwrap()
            .is_some());
        let mut other_rows = params.clone();
        other_rows["candidates"] = json!([]);
        assert!(rendered_region_drift(&older_template, &other_rows)
            .unwrap()
            .is_some());
    }
}
