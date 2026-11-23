//! Output formatter for the CLI. Pretty by default, JSON via `--json`.

use anyhow::Result;
use serde_json::Value;
use std::io::{IsTerminal, Write};

use crate::librarian::tools::derived_read::reference_of;

#[derive(Debug, Clone, Copy, Default)]
pub struct OutputOpts {
    pub json: bool,
    pub no_color: bool,
}

/// Resolve `--no-color` based on stdout capability when not explicitly set.
fn effective_no_color(opts: &OutputOpts) -> bool {
    opts.no_color || !std::io::stdout().is_terminal()
}

pub(crate) enum Shape {
    FindResult,
    GetResult,
    GraphResult,
    StateAtResult,
    EventList,
    StaleList,
    WriteAck,
    Unknown,
}

pub(crate) fn infer_shape(v: &Value) -> Shape {
    if is_write_ack(v) {
        return Shape::WriteAck;
    }
    // doc(action="event_list") returns a bare JSON array — disambiguate by
    // checking first item for event-shaped keys.
    if let Some(arr) = v.as_array() {
        if let Some(first) = arr.first() {
            if first.get("kind").is_some() && first.get("created_at").is_some() {
                return Shape::EventList;
            }
        }
    }
    if let Some(obj) = v.as_object() {
        // doc(action="list_stale") returns {count, threshold_hours, items, next_step}.
        // Match on `threshold_hours` + `items` before the generic FindResult
        // check below (FindResult uses `items` + `total`).
        if obj.contains_key("threshold_hours") && obj.contains_key("items") {
            return Shape::StaleList;
        }
        // EventList can also arrive as an object ({items, count, truncated} from
        // timeline::call). Event rows carry `created_at` (find items do not), so
        // this is unambiguous vs FindResult and independent of any `total` field.
        if let Some(first) = obj
            .get("items")
            .and_then(|i| i.as_array())
            .and_then(|a| a.first())
        {
            if first.get("kind").is_some() && first.get("created_at").is_some() {
                return Shape::EventList;
            }
        }
        if obj.contains_key("items") && obj.contains_key("total") {
            return Shape::FindResult;
        }
        if obj.contains_key("nodes") && obj.contains_key("edges") {
            return Shape::GraphResult;
        }
        if obj.contains_key("as_of") && obj.contains_key("status_at_as_of") {
            return Shape::StateAtResult;
        }
        // A `get` result names its document by `id`, or by `key` once the derived path leaves
        // `id` out where a key can address the document (E4c-2), and carries the `body`.
        if (obj.contains_key("id") || obj.contains_key("key")) && obj.contains_key("body") {
            return Shape::GetResult;
        }
    }
    Shape::Unknown
}

/// The keys a write acknowledgement may carry and still be only an acknowledgement: the status,
/// the `link` twin note and the location `name_the_target` puts on a bare answer (`abs_path` and
/// `rel_path` on the old path, `key` and `rel_path` on the derived path).
const ACK_KEYS: [&str; 7] = [
    "status",
    "ok",
    "text_twin",
    "abs_path",
    "rel_path",
    "key",
    "requested_id",
];

/// Is `v` a write acknowledgement: the bare `"ok"` of a no-echo write, or that answer once
/// `name_the_target` has named where the write landed (`{status:"ok", abs_path, rel_path}`, or
/// `{status:"ok", key, rel_path}` on the derived path), or the `{ok:true, text_twin, ..}` of a
/// `link` whose text twin was skipped. An object that carries any other key says something more
/// (a `superseded` block, an `id`) and is not one.
fn is_write_ack(v: &Value) -> bool {
    if v.as_str() == Some("ok") {
        return true;
    }
    let Some(obj) = v.as_object() else {
        return false;
    };
    let says_ok = obj.get("status").and_then(Value::as_str) == Some("ok")
        || obj.get("ok").and_then(Value::as_bool) == Some(true);
    says_ok && obj.keys().all(|k| ACK_KEYS.contains(&k.as_str()))
}

/// Print to stdout — main entrypoint used by every verb after a tool call.
pub fn print(value: &Value, opts: &OutputOpts) -> Result<()> {
    let stdout = std::io::stdout();
    let mut h = stdout.lock();
    write_value(value, opts, &mut h)
}

pub(crate) fn write_value<W: Write>(value: &Value, opts: &OutputOpts, w: &mut W) -> Result<()> {
    let no_color = effective_no_color(opts);
    if opts.json {
        serde_json::to_writer_pretty(&mut *w, value)?;
        writeln!(w)?;
        return Ok(());
    }
    match infer_shape(value) {
        Shape::WriteAck => write_ack(value, no_color, w),
        Shape::FindResult => write_find_table(value, no_color, w),
        Shape::GetResult => write_get_summary(value, no_color, w),
        Shape::GraphResult => write_graph_tree(value, no_color, w),
        Shape::StateAtResult => write_state_summary(value, no_color, w),
        Shape::EventList => write_event_list(value, no_color, w),
        Shape::StaleList => write_stale_list(value, no_color, w),
        // Other pretty branches land in later tasks. Until then, fall back
        // to JSON for everything else so output is never silent.
        _ => fallback_json(value, w),
    }
}

fn write_ack<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    // "ok" string → "ok". {"status":"ok", abs_path, rel_path} or {"status":"ok", key, rel_path}
    // → "ok": the landed path is in `--json`. {"ok":true, "text_twin":"skipped: …"} → "ok" and the reason the twin line was not
    // written, which the answer exists to give. An answer that carries an `id` is not an
    // acknowledgement (`is_write_ack` refuses it) and does not come here.
    if let Some(obj) = value.as_object() {
        writeln!(w, "ok")?;
        if let Some(twin) = obj.get("text_twin").and_then(|v| v.as_str()) {
            writeln!(w, "text twin: {twin}")?;
        }
        return Ok(());
    }
    writeln!(w, "ok")?;
    Ok(())
}

fn fallback_json<W: Write>(value: &Value, w: &mut W) -> Result<()> {
    serde_json::to_writer_pretty(&mut *w, value)?;
    writeln!(w)?;
    Ok(())
}

fn write_find_table<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    let items = value.get("items").and_then(|v| v.as_array());
    let Some(items) = items else {
        return fallback_json(value, w);
    };
    if items.is_empty() {
        writeln!(w, "(no results)")?;
        return Ok(());
    }
    // Compute column widths from the data so each row aligns. The first column names the document:
    // its `id`, or its `key` where the derived path leaves `id` out (E4c-2).
    let mut widths = [8usize, 7, 7, 40]; // id, kind, status, title (rel_path follows wrapped)
    for it in items {
        let id = reference_of(it).unwrap_or_default();
        let kind = it.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let status = it.get("status").and_then(|v| v.as_str()).unwrap_or("");
        let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("");
        widths[0] = widths[0].max(id.len());
        widths[1] = widths[1].max(kind.len());
        widths[2] = widths[2].max(status.len());
        widths[3] = widths[3].max(title.len()).min(60);
    }
    writeln!(
        w,
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  rel_path",
        "id",
        "kind",
        "status",
        "title",
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w3 = widths[3]
    )?;
    for it in items {
        let id = reference_of(it).unwrap_or_default();
        let kind = it.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let status = it.get("status").and_then(|v| v.as_str()).unwrap_or("");
        let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let rel_path = it.get("rel_path").and_then(|v| v.as_str()).unwrap_or("");
        let title_trunc = if title.len() > widths[3] {
            format!("{}…", &title[..widths[3].saturating_sub(1)])
        } else {
            title.to_string()
        };
        writeln!(
            w,
            "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {}",
            id,
            kind,
            status,
            title_trunc,
            rel_path,
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3]
        )?;
    }
    if let Some(total) = value.get("total").and_then(|v| v.as_u64()) {
        if (total as usize) > items.len() {
            writeln!(
                w,
                "\nShowing {} of {} — narrow with --kind / --tag / --filter, or paginate with --offset.",
                items.len(),
                total
            )?;
        }
    }
    Ok(())
}

fn write_get_summary<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    let id = reference_of(value).unwrap_or_else(|| "?".to_string());
    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("(untitled)");
    let kind = value.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
    let status = value.get("status").and_then(|v| v.as_str()).unwrap_or("?");
    writeln!(w, "{title}  [{kind}/{status}]  {id}")?;
    // The key is how a document is named; it is `null` when the file name gives none.
    if let Some(key) = value.get("key").and_then(|v| v.as_str()) {
        writeln!(w, "key: {key}")?;
    }
    // The repository-relative path is the one every derived read has; the old catalog names the
    // file in `abs_path` only.
    let path = ["rel_path", "abs_path"]
        .iter()
        .find_map(|k| value.get(*k).and_then(|v| v.as_str()));
    if let Some(path) = path {
        writeln!(w, "{path}")?;
    }
    writeln!(w)?;
    if let Some(body) = value.get("body").and_then(|v| v.as_str()) {
        writeln!(w, "{body}")?;
    } else {
        // No body field — print the whole JSON as a fallback so users still see the data.
        fallback_json(value, w)?;
    }
    Ok(())
}

fn write_graph_tree<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    let nodes = value
        .get("nodes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let edges = value
        .get("edges")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    if nodes.is_empty() {
        writeln!(w, "(empty graph)")?;
        return Ok(());
    }
    // An artifact node names its document by `id`, or by `key` where the derived path leaves `id`
    // out (E4c-2); an event or source node has its own `id`. The edges' `src` and `dst` name nodes
    // the same way (`graph` emits `src`/`dst`).
    let id_to_title: std::collections::HashMap<String, String> = nodes
        .iter()
        .filter_map(|n| {
            let id = reference_of(n)?;
            let title = n
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("(untitled)")
                .to_string();
            Some((id, title))
        })
        .collect();

    let root = nodes
        .first()
        .and_then(reference_of)
        .unwrap_or_else(|| "?".to_string());
    writeln!(
        w,
        "{} — {}",
        root,
        id_to_title.get(&root).cloned().unwrap_or_default()
    )?;
    for e in &edges {
        let src = e.get("src").and_then(|v| v.as_str()).unwrap_or("");
        let dst = e.get("dst").and_then(|v| v.as_str()).unwrap_or("");
        let rel = e.get("rel").and_then(|v| v.as_str()).unwrap_or("?");
        let other = if src == root { dst } else { src };
        let title = id_to_title.get(other).cloned().unwrap_or_default();
        let arrow = if src == root { "→" } else { "←" };
        writeln!(w, "  {arrow} [{rel}] {other} — {title}")?;
    }
    Ok(())
}

fn write_state_summary<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    let title = value
        .get("frontmatter")
        .and_then(|fm| fm.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("(untitled)");
    let status_at = value
        .get("status_at_as_of")
        .and_then(|v| v.as_str())
        .unwrap_or("?");
    let freshness_now = value
        .get("freshness_now")
        .and_then(|v| v.as_str())
        .unwrap_or("?");

    writeln!(w, "{title}")?;
    if let Some(as_of) = value.get("as_of").and_then(|v| v.as_i64()) {
        writeln!(w, "  as_of (ms):       {as_of}")?;
    } else if let Some(as_of) = value.get("as_of").and_then(|v| v.as_str()) {
        writeln!(w, "  as_of:            {as_of}")?;
    } else {
        writeln!(w, "  as_of:            ?")?;
    }
    writeln!(w, "  status_at_as_of:  {status_at}")?;
    writeln!(w, "  freshness_now:    {freshness_now}")?;
    if let Some(chain) = value.get("supersession_chain").and_then(|v| v.as_array()) {
        if !chain.is_empty() {
            writeln!(w, "  supersession_chain ({}):", chain.len())?;
            // The chain holds one reference string per superseded document: an id or a key.
            for item in chain {
                if let Some(reference) = item.as_str() {
                    writeln!(w, "    - {reference}")?;
                }
            }
        }
    }
    Ok(())
}

fn write_event_list<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    // The librarian `doc(action="event_list")` tool returns a bare JSON
    // array of event rows. Accept either a top-level array or an object with
    // an `items` array (defensive, in case the envelope shape evolves).
    let items: &Vec<Value> = if let Some(arr) = value.as_array() {
        arr
    } else if let Some(arr) = value.get("items").and_then(|v| v.as_array()) {
        arr
    } else {
        return fallback_json(value, w);
    };
    if items.is_empty() {
        writeln!(w, "(no events)")?;
        return Ok(());
    }
    writeln!(
        w,
        "{:<16}  {:<16}  {:<12}  payload",
        "created_at", "kind", "author"
    )?;
    for it in items {
        let created = it.get("created_at").and_then(|v| v.as_i64()).unwrap_or(0);
        let kind = it.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
        let author = it.get("author").and_then(|v| v.as_str()).unwrap_or("");
        let payload = it
            .get("payload")
            .map(|v| {
                let s = serde_json::to_string(v).unwrap_or_default();
                if s.len() > 80 {
                    format!("{}…", &s[..79])
                } else {
                    s
                }
            })
            .unwrap_or_default();
        writeln!(
            w,
            "{:<16}  {:<16}  {:<12}  {}",
            created, kind, author, payload
        )?;
    }
    Ok(())
}

fn write_stale_list<W: Write>(value: &Value, _no_color: bool, w: &mut W) -> Result<()> {
    // The librarian `doc(action="list_stale")` tool returns
    // `{count, threshold_hours, items, next_step}` where each item carries
    // `{id, kind, title, abs_path, last_refreshed_at, refresh_count, age_hours}`.
    // Accept either the canonical envelope or a bare-array shape so the
    // renderer is forgiving if the envelope evolves.
    let items: &Vec<Value> = if let Some(arr) = value.as_array() {
        arr
    } else if let Some(arr) = value.get("items").and_then(|v| v.as_array()) {
        arr
    } else {
        return fallback_json(value, w);
    };
    if items.is_empty() {
        writeln!(w, "(no stale artifacts)")?;
        return Ok(());
    }
    writeln!(w, "{:<18}  {:>9}  {:<8}  title", "id", "age_hours", "kind")?;
    for it in items {
        let id = it.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let kind = it.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let age = it
            .get("age_hours")
            .and_then(|v| v.as_i64())
            .map(|h| h.to_string())
            .unwrap_or_else(|| "never".to_string());
        let title = it
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("(untitled)");
        writeln!(w, "{id:<18}  {age:>9}  {kind:<8}  {title}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_mode_emits_pretty_json() {
        let v = json!({"items": [{"id": "abc", "title": "t"}]});
        let mut buf = Vec::new();
        write_value(
            &v,
            &OutputOpts {
                json: true,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("\"items\""));
        assert!(s.ends_with('\n'));
    }

    fn human(v: &Value) -> String {
        let mut buf = Vec::new();
        write_value(
            v,
            &OutputOpts {
                json: false,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        String::from_utf8(buf).unwrap()
    }

    // `Artifact::call` names the path a `link` or `augment` write landed on, which turns the bare
    // `"ok"` into `{status:"ok", abs_path, rel_path}`. The human view keeps printing `ok`; the
    // landed path is for `--json`.
    #[test]
    fn a_named_ok_prints_ok_in_human_mode_and_the_path_in_json() {
        let v = json!({"status": "ok", "abs_path": "/r/docs/a.md", "rel_path": "docs/a.md"});
        assert!(matches!(infer_shape(&v), Shape::WriteAck));
        assert_eq!(human(&v), "ok\n");

        let mut buf = Vec::new();
        write_value(
            &v,
            &OutputOpts {
                json: true,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(
            s.contains("\"rel_path\": \"docs/a.md\"") && s.contains("\"abs_path\""),
            "{s}"
        );
    }
    // On the derived path `name_the_target` names a `link` or `augment` target by `key` and
    // `rel_path` (E4c2-R3, R6): `{status:"ok", key, rel_path}` is still only an acknowledgement and
    // prints `ok`. Where the key cannot address the file the answer also carries `id`, which says
    // more, and prints as JSON.
    #[test]
    fn a_derived_named_ok_prints_ok_in_human_mode() {
        let v = json!({"status": "ok", "key": "2026-11-19-a-thing", "rel_path": "docs/a.md"});
        assert!(matches!(infer_shape(&v), Shape::WriteAck), "{v}");
        assert_eq!(human(&v), "ok\n");

        let null_key = json!({"status": "ok", "key": null, "rel_path": "docs/A.md"});
        assert!(
            matches!(infer_shape(&null_key), Shape::WriteAck),
            "{null_key}"
        );

        let with_id = json!({
            "status": "ok", "key": "a-thing", "rel_path": "docs/a.md", "id": "0123456789abcdef",
        });
        assert!(matches!(infer_shape(&with_id), Shape::Unknown), "{with_id}");
        assert!(human(&with_id).contains("0123456789abcdef"));
    }

    // A `link` whose text twin was skipped answers `{ok:true, text_twin}` with no `status`, and
    // `name_the_target` adds the location. The human view prints `ok` and the reason, which the
    // answer exists to give.
    #[test]
    fn an_ok_with_a_skipped_text_twin_prints_ok_and_the_reason() {
        let bare = json!({"ok": true, "text_twin": "skipped: already present"});
        assert!(matches!(infer_shape(&bare), Shape::WriteAck));
        assert_eq!(human(&bare), "ok\ntext twin: skipped: already present\n");

        let named = json!({
            "ok": true,
            "text_twin": "skipped: already present",
            "abs_path": "/r/docs/a.md",
            "rel_path": "docs/a.md",
            "requested_id": "0123456789abcdef",
        });
        assert!(matches!(infer_shape(&named), Shape::WriteAck));
        assert_eq!(human(&named), "ok\ntext twin: skipped: already present\n");
    }

    // E4c-2: the derived path leaves `id` out of a `get` head where a key can address the document.
    // Without `id` the result is still a `get` result (`infer_shape` once needed both `id` and
    // `body`), so the human view prints the summary and not the raw JSON.
    #[test]
    fn human_get_of_a_result_without_id_is_a_get_summary() {
        let get = json!({
            "title": "T", "kind": "spec", "status": "draft",
            "key": "2026-11-19-a-thing", "rel_path": "docs/a.md", "body": "Body text",
        });
        assert!(matches!(infer_shape(&get), Shape::GetResult));
        assert_eq!(
            human(&get),
            "T  [spec/draft]  2026-11-19-a-thing\nkey: 2026-11-19-a-thing\ndocs/a.md\n\nBody text\n"
        );
        // A body is what makes it a `get` result: a key and a path alone are not one.
        let no_body = json!({"title": "T", "key": "a-thing", "rel_path": "docs/a.md"});
        assert!(matches!(infer_shape(&no_body), Shape::Unknown));
    }

    // The title line names the document the way the next call takes it (`id`, else `key`), and the
    // path line is the repository-relative one when the result has it. Today's derived `get` carries
    // `id`, `abs_path`, `key` and `rel_path`; the old catalog's carries `id` and `abs_path`.
    #[test]
    fn the_human_get_summary_prefers_rel_path_and_titles_by_key() {
        let keyed = json!({
            "title": "T", "kind": "spec", "status": "draft", "key": "a-thing",
            "rel_path": "docs/a.md", "abs_path": "/r/docs/a.md", "body": "b",
        });
        assert!(matches!(infer_shape(&keyed), Shape::GetResult));
        let s = human(&keyed);
        assert_eq!(s.lines().next(), Some("T  [spec/draft]  a-thing"), "{s}");
        assert_eq!(s.lines().nth(2), Some("docs/a.md"), "rel_path first: {s}");
        assert!(!s.contains("/r/docs"), "{s}");

        let both = json!({
            "id": "0123456789abcdef", "title": "T", "kind": "spec", "status": "draft",
            "key": "a-thing", "rel_path": "docs/a.md", "abs_path": "/r/docs/a.md", "body": "b",
        });
        let s = human(&both);
        assert_eq!(
            s.lines().next(),
            Some("T  [spec/draft]  0123456789abcdef"),
            "an item with an `id` is named by it: {s}"
        );

        let old = json!({
            "id": "0123456789abcdef", "title": "T", "kind": "spec", "status": "draft",
            "abs_path": "/r/docs/a.md", "body": "b",
        });
        let s = human(&old);
        assert_eq!(s.lines().nth(1), Some("/r/docs/a.md"), "the old path: {s}");
    }

    // A `find` table names each row by its `id`, else its `key`.
    #[test]
    fn the_human_find_table_names_a_row_without_id_by_its_key() {
        let find = json!({"total": 2, "items": [
            {"kind": "spec", "status": "draft", "title": "A", "key": "a-thing", "rel_path": "docs/a.md"},
            {"id": "0123456789abcdef", "kind": "spec", "status": "draft", "title": "B",
             "key": null, "rel_path": "docs/B.md"},
        ]});
        assert!(matches!(infer_shape(&find), Shape::FindResult));
        let s = human(&find);
        let rows: Vec<&str> = s.lines().skip(1).collect();
        assert!(
            rows[0].starts_with("a-thing") && rows[0].ends_with("docs/a.md"),
            "{s}"
        );
        assert!(
            rows[1].starts_with("0123456789abcdef") && rows[1].ends_with("docs/B.md"),
            "{s}"
        );
    }

    // `graph` emits `src` and `dst` on its edges and names an artifact node by `id`, or by `key`
    // where `id` is left out. The tree names its root and the other end of every edge.
    #[test]
    fn the_human_graph_tree_prints_edges_and_the_root() {
        let by_id = json!({
            "nodes": [
                {"node_type": "artifact", "id": "aaaaaaaaaaaaaaaa", "title": "Alpha"},
                {"node_type": "artifact", "id": "bbbbbbbbbbbbbbbb", "title": "Beta"},
                {"node_type": "artifact", "id": "cccccccccccccccc", "title": "Gamma"},
            ],
            "edges": [
                {"src": "aaaaaaaaaaaaaaaa", "dst": "bbbbbbbbbbbbbbbb", "rel": "implements"},
                {"src": "cccccccccccccccc", "dst": "aaaaaaaaaaaaaaaa", "rel": "cites"},
            ],
        });
        assert!(matches!(infer_shape(&by_id), Shape::GraphResult));
        assert_eq!(
            human(&by_id),
            "aaaaaaaaaaaaaaaa \u{2014} Alpha\n\
             \u{20}\u{20}\u{2192} [implements] bbbbbbbbbbbbbbbb \u{2014} Beta\n\
             \u{20}\u{20}\u{2190} [cites] cccccccccccccccc \u{2014} Gamma\n"
        );

        let by_key = json!({
            "nodes": [
                {"node_type": "artifact", "key": "alpha", "title": "Alpha"},
                {"node_type": "artifact", "key": "beta", "title": "Beta"},
                {"node_type": "artifact", "id": "cccccccccccccccc", "key": null, "title": "Gamma"},
            ],
            "edges": [
                {"src": "alpha", "dst": "beta", "rel": "implements"},
                {"src": "cccccccccccccccc", "dst": "alpha", "rel": "cites"},
            ],
        });
        assert!(matches!(infer_shape(&by_key), Shape::GraphResult));
        assert_eq!(
            human(&by_key),
            "alpha \u{2014} Alpha\n\
             \u{20}\u{20}\u{2192} [implements] beta \u{2014} Beta\n\
             \u{20}\u{20}\u{2190} [cites] cccccccccccccccc \u{2014} Gamma\n"
        );
    }

    // `state_at` and `workspace_state_at` give `supersession_chain` as one string per superseded
    // document (an id or a key), not as objects.
    #[test]
    fn the_human_state_summary_prints_the_supersession_chain() {
        let state = json!({
            "as_of": 1_700_000_000_000_i64,
            "status_at_as_of": "superseded",
            "freshness_now": "fresh",
            "frontmatter": {"title": "Plan"},
            "supersession_chain": ["old-plan", "0123456789abcdef"],
        });
        assert!(matches!(infer_shape(&state), Shape::StateAtResult));
        let s = human(&state);
        assert!(
            s.contains("  supersession_chain (2):\n    - old-plan\n    - 0123456789abcdef\n"),
            "{s}"
        );
    }

    // `{status:"ok", id}` is not an acknowledgement: an answer that carries an `id` says more and
    // prints as the JSON it is, which keeps the `id` visible.
    #[test]
    fn an_ok_that_carries_an_id_is_not_an_acknowledgement() {
        for v in [
            json!({"ok": true, "id": "0123456789abcdef"}),
            json!({"status": "ok", "id": "0123456789abcdef"}),
        ] {
            assert!(matches!(infer_shape(&v), Shape::Unknown), "{v}");
            assert!(human(&v).contains("0123456789abcdef"), "{v}");
        }
    }

    // A `get` that names the document's key shows it in the human view; a key that is `null` (the
    // file name gives none) shows nothing and does not break the view. (`create` answers
    // `{id, abs_path, rel_path, key}` with no `status`, so it is not an acknowledgement and prints
    // as JSON.)
    #[test]
    fn human_get_view_shows_the_key() {
        let get = json!({
            "id": "0123456789abcdef", "title": "T", "kind": "spec", "status": "draft",
            "key": "2026-11-19-a-thing", "rel_path": "docs/a.md", "body": "Body text",
        });
        let s = human(&get);
        assert!(s.contains("key: 2026-11-19-a-thing"), "{s}");
        assert!(
            s.contains("docs/a.md"),
            "a derived get without abs_path names rel_path: {s}"
        );

        let no_key =
            json!({"id": "x", "title": "T", "key": null, "rel_path": "docs/a.md", "body": "b"});
        let s = human(&no_key);
        assert!(!s.contains("key:"), "a null key is not printed: {s}");
        assert!(s.ends_with("\nb\n"), "the body still prints: {s}");
    }

    // The acknowledgement shapes are narrow: an answer that says more is not collapsed to `ok`.
    #[test]
    fn an_ok_that_carries_more_is_not_an_acknowledgement() {
        let supersedes = json!({
            "ok": true,
            "superseded": {"id": "x", "status": "superseded", "previous_status": "draft"},
            "text_twin": "written",
        });
        assert!(matches!(infer_shape(&supersedes), Shape::Unknown));
        assert!(human(&supersedes).contains("superseded"));

        // A document whose own status is "ok" is still a `get` result.
        let doc = json!({"id": "x", "body": "b", "status": "ok"});
        assert!(matches!(infer_shape(&doc), Shape::GetResult));
        // `ok: false` and a bare `status` of another value are not acknowledgements.
        assert!(!is_write_ack(&json!({"ok": false})));
        assert!(!is_write_ack(&json!({"status": "done"})));
    }

    #[test]
    fn unknown_shape_falls_back_to_json() {
        // A bare string the shape inferrer doesn't recognise.
        let v = json!("ok");
        let mut buf = Vec::new();
        write_value(
            &v,
            &OutputOpts {
                json: false,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        let s = String::from_utf8(buf).unwrap();
        // Either "ok" recognised as a WriteAck or fallback JSON — both must include "ok".
        assert!(s.contains("ok"), "expected 'ok' in output; got: {s}");
    }

    #[test]
    fn infer_shape_recognises_find_result() {
        let v = json!({"items": [{"id":"a"}], "total": 1});
        assert!(matches!(infer_shape(&v), Shape::FindResult));
    }

    #[test]
    fn infer_shape_unknown_for_arbitrary_object() {
        let v = json!({"weird": "shape"});
        assert!(matches!(infer_shape(&v), Shape::Unknown));
    }

    #[test]
    fn infer_shape_recognises_state_at_result() {
        let v = json!({
            "as_of": 1_700_000_000_000_i64,
            "status_at_as_of": "active",
            "frontmatter": {"title": "Test"}
        });
        assert!(matches!(infer_shape(&v), Shape::StateAtResult));
    }

    #[test]
    fn pretty_event_list_renders_header_and_rows() {
        // Real envelope: bare JSON array of event rows with keys matching
        // librarian's timeline::call output (id, kind, payload, created_at, author).
        let v = json!([
            {
                "id": "ev-1",
                "kind": "note",
                "payload": {"text": "hello"},
                "created_at": 1_700_000_000_000_i64,
                "author": "alice"
            }
        ]);
        let mut buf = Vec::new();
        write_value(
            &v,
            &OutputOpts {
                json: false,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(
            s.lines()
                .any(|l| l.contains("created_at") && l.contains("kind")),
            "expected header; got: {s}"
        );
        assert!(s.contains("note"), "expected event kind; got: {s}");
        assert!(s.contains("1700000000000"), "expected timestamp; got: {s}");
    }

    #[test]
    fn pretty_stale_list_renders_header_and_rows() {
        // Real envelope shape from `doc::call(action="list_stale")`:
        // `{count, threshold_hours, items, next_step}` with per-item keys
        // `{id, kind, title, abs_path, last_refreshed_at, refresh_count, age_hours}`.
        let v = json!({
            "count": 1,
            "threshold_hours": 24,
            "items": [
                {
                    "id": "abc123",
                    "kind": "spec",
                    "title": "Old Spec",
                    "abs_path": "/tmp/old.md",
                    "last_refreshed_at": "2026-04-01T00:00:00Z",
                    "refresh_count": 2,
                    "age_hours": 999
                }
            ],
            // INERT fixture value: `write_stale_list` prints whatever `next_step` string it
            // is handed and never parses it, so this text pins nothing about the runtime.
            // The real string now lives at `src/librarian/tools/refresh_stale.rs:91` and
            // reads `Call doc(action="gather", id=...) on each item`. Left as the stale
            // literal deliberately — do not "fix" it believing it is a contract.
            "next_step": "Call artifact_refresh(id) on each item …"
        });
        let mut buf = Vec::new();
        write_value(
            &v,
            &OutputOpts {
                json: false,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(
            s.lines()
                .any(|l| l.contains("id") && l.contains("age_hours") && l.contains("title")),
            "expected header; got: {s}"
        );
        assert!(s.contains("abc123"), "expected id; got: {s}");
        assert!(s.contains("Old Spec"), "expected title; got: {s}");
        assert!(s.contains("999"), "expected age_hours rendered; got: {s}");
    }

    #[test]
    fn infer_shape_recognises_stale_list() {
        let v = json!({
            "count": 0,
            "threshold_hours": 24,
            "items": [],
            "next_step": "No stale augmented artifacts in scope."
        });
        assert!(matches!(infer_shape(&v), Shape::StaleList));
    }

    #[test]
    fn infer_shape_recognises_event_list_bare_array() {
        let v = json!([
            {"id": "ev-1", "kind": "note", "created_at": 1_700_000_000_000_i64, "payload": null}
        ]);
        assert!(matches!(infer_shape(&v), Shape::EventList));
    }

    #[test]
    fn infer_shape_recognises_event_list_object() {
        // timeline::call wraps events as {items, count, truncated} (no `total`);
        // must still resolve to EventList so the CLI renders the table, not JSON.
        let v = json!({
            "items": [
                {"id": "ev-1", "kind": "note", "created_at": 1_700_000_000_000_i64, "payload": null}
            ],
            "count": 1,
            "truncated": true
        });
        assert!(matches!(infer_shape(&v), Shape::EventList));
    }

    #[test]
    fn pretty_find_result_renders_table_with_id_kind_status_title() {
        let v = json!({
            "items": [
                {"id":"abcd1234","kind":"tracker","status":"active","title":"Ship Feature X","rel_path":"docs/trackers/x.md"},
                {"id":"bbbb5678","kind":"spec","status":"draft","title":"Design Y","rel_path":"docs/specs/y.md"}
            ],
            "total": 2
        });
        let mut buf = Vec::new();
        write_value(
            &v,
            &OutputOpts {
                json: false,
                no_color: true,
            },
            &mut buf,
        )
        .unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("abcd1234"), "row 1 id missing; got: {s}");
        assert!(
            s.contains("Ship Feature X"),
            "row 1 title missing; got: {s}"
        );
        assert!(
            s.contains("docs/specs/y.md"),
            "row 2 rel_path missing; got: {s}"
        );
        // The "kind | status" axis should be visible regardless of exact framing.
        assert!(s.contains("tracker"));
        assert!(s.contains("draft"));
        // The table must NOT be JSON — assert the column-header line is present
        // so a JSON fallback would visibly fail this test.
        assert!(
            s.lines().any(|line| line.contains("id")
                && line.contains("kind")
                && line.contains("status")
                && line.contains("title")),
            "expected a table header line; got: {s}"
        );
    }
}
