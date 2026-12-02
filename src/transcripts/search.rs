//! Search over indexed transcripts, with metadata in every hit.

use super::layout::{header_above, meta_path, Header, SessionMeta};
use super::Speaker;
use crate::retrieval::client::RetrievalClient;
use crate::retrieval::search::{Hit, SearchOpts};
use anyhow::Context;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// Candidates fetched per wanted hit, because filters run after the query.
const OVERFETCH: usize = 5;
/// Longest excerpt, in characters.
const EXCERPT_CHARS: usize = 800;

#[derive(Debug, Clone)]
pub struct SearchArgs {
    pub query: String,
    /// Case-sensitive substring of the project directory name.
    pub project: Option<String>,
    pub profile: Option<String>,
    /// Prefix of the session id.
    pub session: Option<String>,
    pub speaker: Option<Speaker>,
    /// Inclusive ISO lower bound.
    pub since: Option<String>,
    /// Inclusive ISO upper bound of the whole period given.
    pub until: Option<String>,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptHit {
    pub harness: String,
    pub profile: String,
    pub project: String,
    pub session_id: String,
    pub uuid8: String,
    pub timestamp: String,
    pub speaker: String,
    pub cwd: String,
    pub file: String,
    pub start_line: i64,
    pub end_line: i64,
    pub excerpt: String,
    pub score: f32,
}

/// The index path prefix a search is scoped to.
pub fn scope_path(profile: Option<&str>) -> String {
    match profile {
        Some(p) => format!("claude-code/{p}"),
        None => "claude-code".to_string(),
    }
}

/// Project substring and session prefix, on the parsed path.
pub fn path_matches(project: &str, session_id: &str, a: &SearchArgs) -> bool {
    a.project.as_deref().is_none_or(|p| project.contains(p))
        && a.session
            .as_deref()
            .is_none_or(|s| session_id.starts_with(s))
}

/// Speaker and inclusive time bounds.
pub fn keep(h: &Header, a: &SearchArgs) -> bool {
    if a.speaker.is_some_and(|s| s != h.speaker) {
        return false;
    }
    let ts = h.timestamp.as_str();
    if let Some(since) = a.since.as_deref() {
        if cut(ts, since.len()) < since {
            return false;
        }
    }
    if let Some(until) = a.until.as_deref() {
        if cut(ts, until.len()) > until {
            return false;
        }
    }
    true
}

/// `ts` truncated to `n` bytes (timestamps are ASCII); whole when `n` is longer.
fn cut(ts: &str, n: usize) -> &str {
    if n >= ts.len() {
        ts
    } else {
        &ts[..n]
    }
}

/// `(profile, project, session_id)` from `claude-code/<profile>/<project>/<session>.<NNNN>.md`.
fn parse_path(file: &str) -> Option<(&str, &str, &str)> {
    let mut it = file.split('/');
    let (h, profile, project, name) = (it.next()?, it.next()?, it.next()?, it.next()?);
    if h != "claude-code" || it.next().is_some() {
        return None;
    }
    let stem = name.strip_suffix(".md")?;
    let (session, digits) = stem.rsplit_once('.')?;
    if session.is_empty()
        || profile.is_empty()
        || project.is_empty()
        || digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((profile, project, session))
}

/// Join a hit with its header and sidecar. Pure.
pub fn assemble_hit(
    file_text: &str,
    meta: &SessionMeta,
    hit: &Hit,
) -> Option<(Header, TranscriptHit)> {
    let (profile, project, session) = parse_path(&hit.file_path)?;
    let header = header_above(file_text, hit.start_line.max(1) as usize)?;
    let th = TranscriptHit {
        harness: "claude-code".to_string(),
        profile: profile.to_string(),
        project: project.to_string(),
        session_id: session.to_string(),
        uuid8: header.uuid8.clone(),
        timestamp: header.timestamp.clone(),
        speaker: header.speaker.as_str().to_string(),
        cwd: meta.cwd.clone(),
        file: hit.file_path.clone(),
        start_line: hit.start_line,
        end_line: hit.end_line,
        excerpt: hit.content.chars().take(EXCERPT_CHARS).collect(),
        score: hit.score,
    };
    Some((header, th))
}

pub async fn search(out: &Path, a: &SearchArgs) -> anyhow::Result<Vec<TranscriptHit>> {
    let client = RetrievalClient::from_env(Some(out))
        .await
        .with_context(|| format!("{} is not a searchable index", out.display()))?;
    let mut opts = SearchOpts::new(a.limit * OVERFETCH);
    opts.rerank = false;
    opts.path = Some(scope_path(a.profile.as_deref()));
    let page = client
        .search_code("transcripts", &a.query, opts)
        .await
        .with_context(|| format!("searching the transcripts index of {}", out.display()))?;

    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    let mut metas: HashMap<(String, String), SessionMeta> = HashMap::new();
    let mut found = Vec::new();
    for hit in &page.hits {
        if found.len() >= a.limit {
            break;
        }
        let Some((profile, _, session)) = parse_path(&hit.file_path) else {
            continue;
        };
        let text = texts
            .entry(hit.file_path.clone())
            .or_insert_with(|| std::fs::read_to_string(out.join(&hit.file_path)).ok());
        let Some(text) = text.as_deref() else {
            continue;
        };
        let meta = metas
            .entry((profile.to_string(), session.to_string()))
            .or_insert_with(|| {
                std::fs::read_to_string(meta_path(out, profile, session))
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default()
            });
        let Some((header, th)) = assemble_hit(text, meta, hit) else {
            continue;
        };
        if path_matches(&th.project, &th.session_id, a) && keep(&header, a) {
            found.push(th);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcripts::layout::render_turn;
    use crate::transcripts::Turn;

    fn args() -> SearchArgs {
        SearchArgs {
            query: "q".into(),
            project: None,
            profile: None,
            session: None,
            speaker: None,
            since: None,
            until: None,
            limit: 10,
        }
    }

    fn hdr(ts: &str, sp: Speaker) -> Header {
        Header {
            timestamp: ts.into(),
            speaker: sp,
            uuid8: "0123abcd".into(),
        }
    }

    fn turn(uuid: &str, ts: &str, sp: Speaker, text: &str) -> Turn {
        Turn {
            uuid: uuid.into(),
            timestamp: format!("{ts}.000Z"),
            speaker: sp,
            cwd: "/w".into(),
            git_branch: "main".into(),
            text: text.into(),
        }
    }

    fn hit(path: &str, start: i64, end: i64) -> Hit {
        Hit {
            chunk_id: "c".into(),
            file_path: path.into(),
            start_line: start,
            end_line: end,
            content: "chunk text".into(),
            score: 0.5,
            rerank_score: None,
        }
    }

    #[test]
    fn scope_path_is_the_harness_or_harness_and_profile() {
        assert_eq!(scope_path(None), "claude-code");
        assert_eq!(scope_path(Some("main")), "claude-code/main");
    }

    #[test]
    fn keep_filters_by_speaker_and_by_inclusive_time_bounds() {
        let op = hdr("2026-12-01T23:59:59", Speaker::Operator);
        let next = hdr("2026-12-02T00:00:00", Speaker::Agent);
        let mut a = args();
        a.speaker = Some(Speaker::Operator);
        assert!(keep(&op, &a));
        assert!(!keep(&next, &a));

        let mut a = args();
        a.until = Some("2026-12-01".into());
        assert!(keep(&op, &a));
        assert!(!keep(&next, &a));
        a.until = Some("2026-12-01T23:59:59".into());
        assert!(keep(&op, &a));
        a.until = Some("2026-12-01T23:59:58".into());
        assert!(!keep(&op, &a));

        let mut a = args();
        a.since = Some("2026-12-02".into());
        assert!(!keep(&op, &a));
        assert!(keep(&next, &a));
        a.since = Some("2026-12-02T00:00:00".into());
        assert!(keep(&next, &a));
        a.since = Some("2026-12-02T00:00:01".into());
        assert!(!keep(&next, &a));
    }

    #[test]
    fn path_matches_takes_project_as_substring_and_session_as_prefix() {
        let mut a = args();
        assert!(path_matches("-home-m-codescout", "abc123", &a));
        a.project = Some("codescout".into());
        assert!(path_matches("-home-m-codescout", "abc123", &a));
        assert!(!path_matches("-home-m-other", "abc123", &a));
        assert!(!path_matches("-home-m-CodeScout", "abc123", &a));
        a.session = Some("abc".into());
        assert!(path_matches("-home-m-codescout", "abc123", &a));
        assert!(!path_matches("-home-m-codescout", "zabc123", &a));
    }

    #[test]
    fn a_hit_in_a_long_turn_takes_its_speaker_and_time_from_the_header_above_it() {
        let mut body = String::from("## Notes\n");
        for i in 0..60 {
            body.push_str(&format!("line {i}\n"));
        }
        let mut text = render_turn(&turn(
            "0123abcd-1",
            "2026-12-01T10:00:00",
            Speaker::Operator,
            "question",
        ));
        text.push_str(&render_turn(&turn(
            "feedbeef-2",
            "2026-12-01T10:05:00",
            Speaker::Agent,
            &body,
        )));
        let deep = text.lines().count() as i64 - 5;
        let h = hit("claude-code/main/proj/sess.0001.md", deep, deep + 3);
        let (header, th) = assemble_hit(&text, &SessionMeta::default(), &h).unwrap();
        assert_eq!(header.speaker, Speaker::Agent);
        assert_eq!(th.uuid8, "feedbeef");
        assert_eq!(th.timestamp, "2026-12-01T10:05:00");
        assert_eq!(th.speaker, "agent");
    }

    #[test]
    fn a_hit_carries_every_field_from_path_header_and_sidecar() {
        let text = render_turn(&turn(
            "0123abcd-1",
            "2026-12-01T10:00:00",
            Speaker::Operator,
            "hello",
        ));
        let meta = SessionMeta {
            cwd: "/home/m/proj".into(),
            ..Default::default()
        };
        let mut h = hit("claude-code/main/-home-m-proj/sess.id.0003.md", 3, 5);
        h.content = "x".repeat(900);
        let (_, th) = assemble_hit(&text, &meta, &h).unwrap();
        assert_eq!(
            th,
            TranscriptHit {
                harness: "claude-code".into(),
                profile: "main".into(),
                project: "-home-m-proj".into(),
                session_id: "sess.id".into(),
                uuid8: "0123abcd".into(),
                timestamp: "2026-12-01T10:00:00".into(),
                speaker: "operator".into(),
                cwd: "/home/m/proj".into(),
                file: "claude-code/main/-home-m-proj/sess.id.0003.md".into(),
                start_line: 3,
                end_line: 5,
                excerpt: "x".repeat(800),
                score: 0.5,
            }
        );
        let (_, th) = assemble_hit(&text, &SessionMeta::default(), &h).unwrap();
        assert_eq!(th.cwd, "");
    }

    #[test]
    fn a_path_that_is_not_a_segment_path_yields_none() {
        let text = render_turn(&turn(
            "0123abcd-1",
            "2026-12-01T10:00:00",
            Speaker::Agent,
            "x",
        ));
        let m = SessionMeta::default();
        for p in [
            "notes.md",
            "claude-code/main/proj/sess.md",
            "claude-code/main/proj/sess.00a1.md",
            "claude-code/main/sess.0001.md",
            "codex/main/proj/sess.0001.md",
            "claude-code/main/proj/x/sess.0001.md",
        ] {
            assert!(assemble_hit(&text, &m, &hit(p, 1, 2)).is_none(), "{p}");
        }
        // a valid path but no header above the line
        assert!(assemble_hit(
            "no header",
            &m,
            &hit("claude-code/main/proj/s.0001.md", 1, 1)
        )
        .is_none());
    }
}
