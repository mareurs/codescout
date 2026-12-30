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
        // `doc(action="find")` answers `{count, items, scope, hints, index?}` (find.rs builds the
        // one response for the keyword and the semantic path). `scope` is what tells it apart from
        // an empty event list, which is `{items, count, truncated}`.
        if obj.get("items").is_some_and(Value::is_array)
            && obj.contains_key("count")
            && obj.get("scope").is_some_and(Value::is_object)
        {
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
/// the `link` twin note and the location a write names its document by (`key` and `rel_path`).
const ACK_KEYS: [&str; 5] = ["status", "ok", "text_twin", "rel_path", "key"];

/// Is `v` a write acknowledgement: the bare `"ok"` of a no-echo write, or that answer once the write
/// has named where it landed (`{status:"ok", key, rel_path}`), or the `{ok:true, text_twin, ..}` of
/// a `link` whose text twin was skipped. An object that carries any other key says something more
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
    // A derived key is the file name without `.md`, so a row whose `rel_path` ends in
    // `<key>.md` is already named by its path. The `id/key` column shows only a reference the path
    // does not give (an `id`, or a key that is not the file name), and is left out when no row on
    // the page has one.
    let rows: Vec<[String; 5]> = items
        .iter()
        .map(|it| {
            let field = |k: &str| it.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let rel_path = field("rel_path");
            let reference = reference_of(it).unwrap_or_default();
            let stem = std::path::Path::new(&rel_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let extra = if reference == stem {
                String::new()
            } else {
                reference
            };
            [
                extra,
                field("kind"),
                field("status"),
                field("title"),
                rel_path,
            ]
        })
        .collect();
    let show_ref = rows.iter().any(|r| !r[0].is_empty());
    // Widths count chars, as `{:<w$}` pads by chars: a title with `—` or diacritics aligns and is
    // cut on a char boundary.
    let mut widths = [6usize, 4, 6, 5]; // id/key, kind, status, title (rel_path is last, unpadded)
    for r in &rows {
        for (w, cell) in widths.iter_mut().zip(r.iter()) {
            *w = (*w).max(cell.chars().count());
        }
    }
    widths[3] = widths[3].min(60);
    let line = |cells: [&str; 5], w: &mut W| -> Result<()> {
        if show_ref {
            write!(w, "{:<w0$}  ", cells[0], w0 = widths[0])?;
        }
        writeln!(
            w,
            "{:<w1$}  {:<w2$}  {:<w3$}  {}",
            cells[1],
            cells[2],
            cells[3],
            cells[4],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3]
        )?;
        Ok(())
    };
    line(["id/key", "kind", "status", "title", "rel_path"], w)?;
    for r in &rows {
        let title = &r[3];
        let title_trunc = if title.chars().count() > widths[3] {
            let head: String = title.chars().take(widths[3].saturating_sub(1)).collect();
            format!("{head}…")
        } else {
            title.clone()
        };
        line([&r[0], &r[1], &r[2], &title_trunc, &r[4]], w)?;
    }
    // `find` names the rows past this page in `hints.more_in_scope` (absent when there are none).
    // It counts past `offset + count`, so it is not a total.
    let more = value
        .pointer("/hints/more_in_scope")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if more > 0 {
        writeln!(
            w,
            "\n{more} more match — narrow with --kind / --tag / --filter, or paginate with --offset."
        )?;
    }
    // A semantic page over a store that lacks vectors for some chunks is not the whole answer.
    if let Some(cov) = value.get("semantic_coverage") {
        let embedded = cov.get("embedded").and_then(Value::as_u64).unwrap_or(0);
        let chunks = cov.get("chunks").and_then(Value::as_u64).unwrap_or(0);
        if embedded < chunks {
            writeln!(
                w,
                "semantic coverage: {embedded} of {chunks} chunks embedded — this page may be incomplete."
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
    // The repository-relative path is the one every derived read has; a result that carries
    // `abs_path` only is shown by it.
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
                    format!("{}…", crate::tools::safe_truncate(&s, 79))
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

    #[test]
    fn an_event_payload_with_a_multi_byte_char_at_the_cut_is_shortened_before_it() {
        let text = format!("{}{}", "a".repeat(68), "—".repeat(20));
        let v =
            json!([{"created_at": 1, "kind": "note", "author": "me", "payload": {"text": text}}]);
        let mut buf = Vec::new();
        write_event_list(&v, true, &mut buf).unwrap();
        let s = String::from_utf8(buf).unwrap();
        // `{"text":"` is 9 bytes, so the first dash fills bytes 77 to 79 and a cut at byte 79 is inside it.
        let kept = format!("{{\"text\":\"{}…", "a".repeat(68));
        assert!(s.lines().any(|l| l.ends_with(&kept)), "{s}");

        // ASCII is cut at byte 79: the 9 bytes before the text and 70 of its letters.
        let v = json!([{"created_at": 1, "kind": "note", "payload": {"text": "a".repeat(100)}}]);
        let mut buf = Vec::new();
        write_event_list(&v, true, &mut buf).unwrap();
        let s = String::from_utf8(buf).unwrap();
        let kept = format!(" {{\"text\":\"{}…", "a".repeat(70));
        assert!(s.lines().any(|l| l.ends_with(&kept)), "{s}");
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

    // `Artifact::call` names the document a `link` or `augment` write landed on, which turns the
    // bare `"ok"` into `{status:"ok", key, rel_path}`. The human view keeps printing `ok`; the
    // landed path is for `--json`.
    #[test]
    fn a_named_ok_prints_ok_in_human_mode_and_the_path_in_json() {
        let v = json!({"status": "ok", "key": "a", "rel_path": "docs/a.md"});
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
            s.contains("\"rel_path\": \"docs/a.md\"") && s.contains("\"key\": \"a\""),
            "{s}"
        );
    }
    // A `link` or `augment` names its document by `key` and `rel_path` (E4c2-R3, R6):
    // `{status:"ok", key, rel_path}` is still only an acknowledgement and prints `ok`. Where the
    // key cannot address the file the answer also carries `id`, which says more, and prints as
    // JSON.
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
    // names its document by `key` and `rel_path`. The human view prints `ok` and the reason, which the
    // answer exists to give.
    #[test]
    fn an_ok_with_a_skipped_text_twin_prints_ok_and_the_reason() {
        let bare = json!({"ok": true, "text_twin": "skipped: already present"});
        assert!(matches!(infer_shape(&bare), Shape::WriteAck));
        assert_eq!(human(&bare), "ok\ntext twin: skipped: already present\n");

        let named = json!({
            "ok": true,
            "text_twin": "skipped: already present",
            "key": "a-doc",
            "rel_path": "docs/a.md",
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
    // path line is the repository-relative one when the result has it. The derived `get` carries
    // `key` and `rel_path`; a result with `id` and `abs_path` only is titled by the `id` and shows
    // the `abs_path`.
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
        let find = json!({"count": 2, "scope": {"applied": "project"}, "items": [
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

    // The shape `doc(action="find")` answers: `{count, items, scope, hints}`, with no top-level
    // `total` (the human table was unreachable while `infer_shape` looked for one). An empty event
    // list (`{items, count, truncated}`) has no `scope` and is not a find result.
    #[test]
    fn infer_shape_recognises_find_result() {
        let v = json!({"count": 1, "items": [{"key": "a"}], "scope": {"applied": "project"}, "hints": {}});
        assert!(matches!(infer_shape(&v), Shape::FindResult));
        let empty_events = json!({"items": [], "count": 0, "truncated": false});
        assert!(!matches!(infer_shape(&empty_events), Shape::FindResult));
        let old = json!({"items": [{"id": "a"}], "total": 1});
        assert!(matches!(infer_shape(&old), Shape::Unknown));
    }

    // Past this page `find` names the rest in `hints.more_in_scope`; the footer counts from it. A
    // title longer than the column is cut on a char boundary (a byte cut panicked on `—`).
    #[test]
    fn the_human_find_table_counts_the_rest_from_more_in_scope_and_cuts_titles_by_char() {
        // 70 two-byte chars: byte 59 falls inside one.
        let long = "ă".repeat(70);
        let v = json!({
            "count": 1,
            "items": [{"key": "a", "kind": "bug", "status": "open", "title": long, "rel_path": "docs/a.md"}],
            "scope": {"applied": "project"},
            "hints": {"more_in_scope": 4},
        });
        let s = human(&v);
        assert!(s.contains("\n4 more match"), "{s}");
        assert!(s.contains(&format!("{}…", "ă".repeat(59))), "{s}");
        let last = json!({"count": 1, "items": [{"key": "a"}], "scope": {}, "hints": {}});
        assert!(
            !human(&last).contains("more match"),
            "no footer on the last page"
        );
    }

    // When every row's key is already the file stem of `rel_path`, `id/key` would print the same
    // slug twice per row; omit the column. When another row on the same page carries a distinct
    // `id` or `key`, keep the column and leave the redundant cell blank.
    #[test]
    fn the_human_find_table_omits_redundant_key_column_when_rel_path_already_names_it() {
        let same = json!({
            "count": 2,
            "scope": {"applied": "project"},
            "hints": {},
            "items": [
                {"key": "2026-12-01-some-bug", "kind": "bug", "status": "open", "title": "Bug A", "rel_path": "docs/bugs/2026-12-01-some-bug.md"},
                {"key": "plan", "kind": "spec", "status": "active", "title": "Plan", "rel_path": "docs/plan.md"},
            ]
        });
        let s = human(&same);
        let header = s.lines().next().unwrap_or_default();
        assert!(
            header.starts_with("kind") && !header.contains("id/key"),
            "redundant id/key column should be omitted: {s}"
        );
        assert_eq!(
            s.matches("2026-12-01-some-bug").count(),
            1,
            "slug should appear only once (in rel_path): {s}"
        );

        let mixed = json!({
            "count": 2,
            "scope": {"applied": "project"},
            "hints": {},
            "items": [
                {"key": "plan", "kind": "spec", "status": "active", "title": "Plan", "rel_path": "docs/plan.md"},
                {"id": "0123456789abcdef", "key": null, "kind": "bug", "status": "open", "title": "Other", "rel_path": "docs/B.md"},
            ]
        });
        let s = human(&mixed);
        let lines: Vec<&str> = s.lines().collect();
        assert!(lines[0].starts_with("id/key"), "{s}");
        assert!(
            lines[1].starts_with(" ") && lines[1].ends_with("docs/plan.md"),
            "row whose key matches stem leaves id/key blank: {s}"
        );
        assert!(
            lines[2].starts_with("0123456789abcdef") && lines[2].ends_with("docs/B.md"),
            "{s}"
        );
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
            "count": 2,
            "scope": {"applied": "project"},
            "hints": {}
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
