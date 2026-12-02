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

/// The most candidates the vec0 KNN accepts (sqlite-vec `k` limit; the store's own constant is private).
const VEC0_K_CEILING: usize = 4096;

/// Is any narrowing filter set?
pub fn has_filters(a: &SearchArgs) -> bool {
    a.profile.is_some()
        || a.project.is_some()
        || a.session.is_some()
        || a.speaker.is_some()
        || a.since.is_some()
        || a.until.is_some()
}

/// How many nearest chunks to fetch: filters are post-filters, so they get the whole ceiling.
pub fn pool_size(a: &SearchArgs) -> usize {
    if has_filters(a) {
        VEC0_K_CEILING
    } else {
        a.limit.saturating_mul(OVERFETCH).min(VEC0_K_CEILING)
    }
}

/// Profile (exact), project (substring) and session (prefix), on the parsed path.
pub fn path_matches(profile: &str, project: &str, session_id: &str, a: &SearchArgs) -> bool {
    a.profile.as_deref().is_none_or(|p| profile == p)
        && a.project.as_deref().is_none_or(|p| project.contains(p))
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

/// What a search found and what it could not examine.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchOutcome {
    pub hits: Vec<TranscriptHit>,
    /// Hits the retrieval page returned.
    pub candidates: usize,
    /// Candidates removed by `path_matches`, `keep` or a failed `assemble_hit`.
    pub filtered_out: usize,
    /// The retrieval pool was capped; more candidates exist.
    pub more_unseen: bool,
    pub unreadable_files: usize,
    pub bad_sidecars: usize,
}

impl SearchOutcome {
    /// One line naming the scope examined, or `None` for a full, clean result.
    pub fn note(&self, a: &SearchArgs) -> Option<String> {
        if self.hits.len() >= a.limit && self.unreadable_files == 0 && self.bad_sidecars == 0 {
            return None;
        }
        let mut s = format!(
            "{} of {} hits; examined {} candidates under claude-code",
            self.hits.len(),
            a.limit,
            self.candidates
        );
        let mut set = Vec::new();
        if let Some(v) = &a.profile {
            set.push(format!("profile={v}"));
        }
        if let Some(v) = &a.project {
            set.push(format!("project~{v}"));
        }
        if let Some(v) = &a.session {
            set.push(format!("session={v}*"));
        }
        if let Some(v) = a.speaker {
            set.push(format!("speaker={}", v.as_str()));
        }
        if let Some(v) = &a.since {
            set.push(format!("since={v}"));
        }
        if let Some(v) = &a.until {
            set.push(format!("until={v}"));
        }
        s.push_str(&format!("; {} removed by filters", self.filtered_out));
        if !set.is_empty() {
            s.push_str(&format!(" ({})", set.join(", ")));
        }
        if has_filters(a) {
            if self.candidates >= pool_size(a) && self.hits.len() < a.limit {
                s.push_str(&format!(
                    "; only the nearest {} chunks were examined and the filters apply to those: add words that name the topic",
                    self.candidates
                ));
            }
        } else if self.more_unseen {
            s.push_str("; more candidates exist, raise --limit");
        }
        if self.unreadable_files > 0 {
            s.push_str(&format!("; {} unreadable files", self.unreadable_files));
        }
        if self.bad_sidecars > 0 {
            s.push_str(&format!("; {} malformed sidecars", self.bad_sidecars));
        }
        Some(s)
    }
}

pub async fn search(out: &Path, a: &SearchArgs) -> anyhow::Result<SearchOutcome> {
    if a.limit == 0 {
        return Ok(SearchOutcome::default());
    }
    let client = RetrievalClient::from_env(Some(out))
        .await
        .with_context(|| format!("{} is not a searchable index", out.display()))?;
    let mut opts = SearchOpts::new(pool_size(a));
    opts.overfetch = opts.limit; // the store fetches `overfetch` rows; `new` would double it past the ceiling
    opts.rerank = false;
    let page = client
        .search_code("transcripts", &a.query, opts)
        .await
        .with_context(|| format!("searching the transcripts index of {}", out.display()))?;

    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    let mut metas: HashMap<(String, String, String), SessionMeta> = HashMap::new();
    let mut o = SearchOutcome {
        candidates: page.hits.len(),
        more_unseen: page.more_unseen,
        ..Default::default()
    };
    for hit in &page.hits {
        if o.hits.len() >= a.limit {
            break;
        }
        let Some((profile, project, session)) = parse_path(&hit.file_path) else {
            o.filtered_out += 1;
            continue;
        };
        let text = texts.entry(hit.file_path.clone()).or_insert_with(|| {
            let t = std::fs::read_to_string(out.join(&hit.file_path)).ok();
            if t.is_none() {
                o.unreadable_files += 1;
            }
            t
        });
        let Some(text) = text.as_deref() else {
            o.filtered_out += 1;
            continue;
        };
        let meta = metas
            .entry((
                profile.to_string(),
                project.to_string(),
                session.to_string(),
            ))
            .or_insert_with(|| {
                match std::fs::read_to_string(meta_path(out, profile, project, session)) {
                    Err(_) => SessionMeta::default(),
                    Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| {
                        o.bad_sidecars += 1;
                        SessionMeta::default()
                    }),
                }
            });
        match assemble_hit(text, meta, hit) {
            Some((header, th))
                if path_matches(&th.profile, &th.project, &th.session_id, a)
                    && keep(&header, a) =>
            {
                o.hits.push(th)
            }
            _ => o.filtered_out += 1,
        }
    }
    Ok(o)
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
    fn an_unfiltered_query_fetches_limit_times_five() {
        let mut a = args();
        a.limit = 20;
        assert!(!has_filters(&a));
        assert_eq!(pool_size(&a), 100);
    }

    #[test]
    fn a_filtered_query_fetches_up_to_the_vec0_ceiling() {
        for f in 0..6 {
            let mut a = args();
            a.limit = 5;
            match f {
                0 => a.profile = Some("p".into()),
                1 => a.project = Some("p".into()),
                2 => a.session = Some("s".into()),
                3 => a.speaker = Some(Speaker::Agent),
                4 => a.since = Some("2026".into()),
                _ => a.until = Some("2026".into()),
            }
            assert!(has_filters(&a));
            assert_eq!(pool_size(&a), 4096);
        }
    }

    #[test]
    fn limit_times_five_never_overflows_or_passes_the_ceiling() {
        let mut a = args();
        a.limit = usize::MAX;
        assert_eq!(pool_size(&a), 4096);
        a.limit = 1000;
        assert_eq!(pool_size(&a), 4096);
        a.limit = 819;
        assert_eq!(pool_size(&a), 4095);
    }

    #[test]
    fn a_starved_filtered_result_names_the_pool_it_examined() {
        let mut a = args();
        a.limit = 5;
        a.speaker = Some(Speaker::Operator);
        let mut o = outcome(1);
        o.candidates = 4096;
        o.filtered_out = 4095;
        o.more_unseen = true;
        let n = o.note(&a).unwrap();
        assert!(
            n.contains("only the nearest 4096 chunks were examined"),
            "{n}"
        );
        assert!(n.contains("add words that name the topic"), "{n}");
        assert!(n.contains("speaker=operator"), "{n}");
        assert!(!n.contains("raise --limit"), "{n}");
        // filters set but the pool was not exhausted: no starvation clause
        o.candidates = 50;
        assert!(!o.note(&a).unwrap().contains("only the nearest"));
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
    fn path_matches_checks_profile_project_and_session_together() {
        let mut a = args();
        assert!(path_matches("main", "-home-m-codescout", "abc123", &a));
        a.project = Some("codescout".into());
        assert!(path_matches("main", "-home-m-codescout", "abc123", &a));
        assert!(!path_matches("main", "-home-m-other", "abc123", &a));
        assert!(!path_matches("main", "-home-m-CodeScout", "abc123", &a));
        a.session = Some("abc".into());
        assert!(path_matches("main", "-home-m-codescout", "abc123", &a));
        assert!(!path_matches("main", "-home-m-codescout", "zabc123", &a));
        a.profile = Some(".claude-albert".into());
        assert!(!path_matches("main", "-home-m-codescout", "abc123", &a));
        assert!(!path_matches(".claude", "-home-m-codescout", "abc123", &a));
        assert!(path_matches(
            ".claude-albert",
            "-home-m-codescout",
            "abc123",
            &a
        ));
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

    fn outcome(n_hits: usize) -> SearchOutcome {
        let h = TranscriptHit {
            harness: "claude-code".into(),
            profile: "main".into(),
            project: "p".into(),
            session_id: "s".into(),
            uuid8: "0123abcd".into(),
            timestamp: "2026-12-01T10:00:00".into(),
            speaker: "agent".into(),
            cwd: String::new(),
            file: "f".into(),
            start_line: 1,
            end_line: 2,
            excerpt: String::new(),
            score: 0.5,
        };
        SearchOutcome {
            hits: vec![h; n_hits],
            candidates: 50,
            ..Default::default()
        }
    }

    #[test]
    fn a_full_result_with_no_errors_has_no_note() {
        let mut a = args();
        a.limit = 3;
        assert_eq!(outcome(3).note(&a), None);
    }

    #[test]
    fn a_short_result_names_the_scope_examined_and_the_filters_that_removed_hits() {
        let mut a = args();
        a.limit = 5;
        a.profile = Some("main".into());
        a.speaker = Some(Speaker::Operator);
        a.since = Some("2026-12-01".into());
        let mut o = outcome(2);
        o.filtered_out = 48;
        let n = o.note(&a).unwrap();
        assert!(n.contains("2 of 5 hits"), "{n}");
        assert!(n.contains("under claude-code"), "{n}");
        assert!(n.contains("profile=main"), "{n}");
        assert!(n.contains("50 candidates"), "{n}");
        assert!(n.contains("48 removed by filters"), "{n}");
        assert!(n.contains("speaker=operator"), "{n}");
        assert!(n.contains("since=2026-12-01"), "{n}");
        assert!(!n.contains("until") && !n.contains("project"), "{n}");
        assert!(!n.contains("raise --limit"), "{n}");
    }

    #[test]
    fn an_unreadable_file_or_bad_sidecar_gets_a_note_even_when_the_result_is_full() {
        let mut a = args();
        a.limit = 3;
        let mut o = outcome(3);
        o.unreadable_files = 2;
        let n = o.note(&a).unwrap();
        assert!(n.contains("2 unreadable files"), "{n}");
        assert!(!n.contains("malformed"), "{n}");
        let mut o = outcome(3);
        o.bad_sidecars = 1;
        let n = o.note(&a).unwrap();
        assert!(n.contains("1 malformed sidecars"), "{n}");
        assert!(n.contains("claude-code"), "{n}");
    }

    #[test]
    fn a_capped_pool_tells_the_caller_to_raise_the_limit() {
        let mut a = args();
        a.limit = 5;
        let mut o = outcome(1);
        o.more_unseen = true;
        let n = o.note(&a).unwrap();
        assert!(n.contains("raise --limit"), "{n}");
        assert!(n.contains("50 candidates"), "{n}");
    }

    #[test]
    fn an_excerpt_is_cut_at_800_characters_not_bytes() {
        let text = render_turn(&turn(
            "0123abcd-1",
            "2026-12-01T10:00:00",
            Speaker::Agent,
            "x",
        ));
        let mut h = hit("claude-code/main/proj/s.0001.md", 3, 4);
        h.content = "ăș".repeat(600);
        let (_, th) = assemble_hit(&text, &SessionMeta::default(), &h).unwrap();
        assert_eq!(th.excerpt.chars().count(), 800);
        assert_eq!(th.excerpt.len(), 1600);
        assert!(th.excerpt.starts_with("ăș") && th.excerpt.ends_with('ș'));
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
