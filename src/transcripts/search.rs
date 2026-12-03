//! Search over indexed transcripts, with metadata in every hit.

use super::layout::{header_above, meta_path, Header, SessionMeta};
use super::{Speaker, HARNESS, PROJECT_ID};
use crate::retrieval::client::RetrievalClient;
use crate::retrieval::code_store::VectorBackend;
use crate::retrieval::search::{Hit, SearchOpts};
use anyhow::Context;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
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

/// Speaker and inclusive time bounds (bounds as `parse_time_bound` returns them).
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

/// A `--since`/`--until` value as an ISO prefix: `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM` or
/// `YYYY-MM-DDTHH:MM:SS`, a space allowed for `T`, a trailing `Z` allowed. All times are UTC.
pub fn parse_time_bound(s: &str) -> Result<String, String> {
    let bad = || {
        format!(
            "invalid time `{s}`: use YYYY-MM-DD, YYYY-MM-DDTHH:MM or YYYY-MM-DDTHH:MM:SS (a space may replace T, a trailing Z is allowed); all times are UTC"
        )
    };
    let t = s.trim();
    let t = t.strip_suffix('Z').unwrap_or(t);
    let mut b = t.as_bytes().to_vec();
    if b.len() > 10 && b[10] == b' ' {
        b[10] = b'T';
    }
    if !matches!(b.len(), 10 | 16 | 19) {
        return Err(bad());
    }
    let shape_ok = b.iter().enumerate().all(|(i, c)| match i {
        4 | 7 => *c == b'-',
        10 => *c == b'T',
        13 | 16 => *c == b':',
        _ => c.is_ascii_digit(),
    });
    if !shape_ok {
        return Err(bad());
    }
    let num = |from: usize| -> u32 { (b[from] - b'0') as u32 * 10 + (b[from + 1] - b'0') as u32 };
    let in_range = (1..=12).contains(&num(5))
        && (1..=31).contains(&num(8))
        && (b.len() < 16 || (num(11) < 24 && num(14) < 60))
        && (b.len() < 19 || num(17) < 60);
    if !in_range {
        return Err(bad());
    }
    String::from_utf8(b).map_err(|_| bad())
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
    if h != HARNESS || it.next().is_some() {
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

/// Join a hit with its header and sidecar. `file` is made absolute under `out`.
pub fn assemble_hit(
    out: &Path,
    file_text: &str,
    meta: &SessionMeta,
    hit: &Hit,
) -> Option<(Header, TranscriptHit)> {
    let (profile, project, session) = parse_path(&hit.file_path)?;
    let header = header_above(file_text, hit.start_line.max(1) as usize)?;
    let th = TranscriptHit {
        harness: HARNESS.to_string(),
        profile: profile.to_string(),
        project: project.to_string(),
        session_id: session.to_string(),
        uuid8: header.uuid8.clone(),
        timestamp: format!("{}Z", header.timestamp),
        speaker: header.speaker.as_str().to_string(),
        cwd: meta.cwd.clone(),
        file: out.join(&hit.file_path).display().to_string(),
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
    /// Distinct profiles among the candidates, sorted.
    pub profiles_seen: Vec<String>,
}

impl SearchOutcome {
    /// One line naming the scope examined, or `None` for a full, clean result.
    pub fn note(&self, a: &SearchArgs) -> Option<String> {
        if self.hits.len() >= a.limit && self.unreadable_files == 0 && self.bad_sidecars == 0 {
            return None;
        }
        let mut s = format!(
            "{} of {} hits in the nearest {} chunks",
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
            if let Some(p) = &a.profile {
                if self.candidates > 0 && !self.profiles_seen.iter().any(|s| s == p) {
                    let seen: Vec<&str> = self
                        .profiles_seen
                        .iter()
                        .take(5)
                        .map(String::as_str)
                        .collect();
                    s.push_str(&format!(
                        "; no candidate is in profile `{p}`: --profile is the exact config directory name such as `.claude-albert`; profiles among the candidates: {}",
                        seen.join(", ")
                    ));
                }
            }
            if self.candidates >= pool_size(a) && self.hits.len() < a.limit {
                s.push_str(&format!(
                    "; only the nearest {} chunks were examined and the filters apply to those: add words that name the topic",
                    self.candidates
                ));
            }
        } else if self.more_unseen {
            s.push_str("; more candidates exist, raise --limit");
        }
        if self.candidates == 0 {
            s.push_str("; the store returned no chunk at all: the index may be empty or stale, run `codescout transcripts sync`");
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

/// The client over the directory's own sqlite-vec store. The text copy lives there (the privacy
/// contract), whatever backend the environment selects for other projects.
async fn client_for(out: &Path) -> anyhow::Result<RetrievalClient> {
    RetrievalClient::from_env_on(Some(out), VectorBackend::SqliteVec)
        .await
        .with_context(|| format!("{} is not a searchable index", out.display()))
}

pub async fn search(out: &Path, a: &SearchArgs) -> anyhow::Result<SearchOutcome> {
    if a.limit == 0 {
        return Ok(SearchOutcome::default());
    }
    let client = client_for(out).await?;
    let mut opts = SearchOpts::new(pool_size(a));
    opts.overfetch = opts.limit; // the store fetches `overfetch` rows; `new` would double it past the ceiling
    opts.rerank = false;
    let page = client
        .search_code(PROJECT_ID, &a.query, opts)
        .await
        .with_context(|| format!("searching the transcripts index of {}", out.display()))?;
    Ok(examine(out, a, &page.hits, page.more_unseen))
}

/// Turn the nearest chunks into hits: the path filter runs first, files are read only for the
/// survivors, then the header filters apply.
fn examine(out: &Path, a: &SearchArgs, hits: &[Hit], more_unseen: bool) -> SearchOutcome {
    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    let mut metas: HashMap<(String, String, String), SessionMeta> = HashMap::new();
    let mut profiles: BTreeSet<String> = BTreeSet::new();
    let mut o = SearchOutcome {
        candidates: hits.len(),
        more_unseen,
        ..Default::default()
    };
    for hit in hits {
        if o.hits.len() >= a.limit {
            break;
        }
        let Some((profile, project, session)) = parse_path(&hit.file_path) else {
            o.filtered_out += 1;
            continue;
        };
        profiles.insert(profile.to_string());
        if !path_matches(profile, project, session, a) {
            o.filtered_out += 1;
            continue;
        }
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
        match assemble_hit(out, text, meta, hit) {
            Some((header, th)) if keep(&header, a) => o.hits.push(th),
            _ => o.filtered_out += 1,
        }
    }
    o.profiles_seen = profiles.into_iter().collect();
    o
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

    /// The index is in the directory's own sqlite-vec store; an environment that selects Qdrant
    /// for other projects must not move the search there (it then examined 0 chunks and said so
    /// only in a note). Runs in a CHILD process so the backend variable is set without touching
    /// the shared suite. Needs the HTTP embed transport: a build without it cannot construct a
    /// client when an embedder url is configured, and the backend choice does not depend on it.
    #[cfg(all(unix, feature = "remote-embed"))]
    #[test]
    fn the_client_uses_sqlite_vec_even_when_the_environment_selects_qdrant() {
        crate::platform::test_child::run(
            module_path!(),
            "the_client_uses_sqlite_vec_even_when_the_environment_selects_qdrant",
            &[("CODESCOUT_VECTOR_BACKEND", Some("qdrant"))],
            || {
                let dir = tempfile::tempdir().unwrap();
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                let client = rt.block_on(client_for(dir.path())).unwrap();
                assert!(
                    client.lite,
                    "the transcripts client must be the sqlite-vec one"
                );
            },
        );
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
        let (header, th) =
            assemble_hit(Path::new("/o"), &text, &SessionMeta::default(), &h).unwrap();
        assert_eq!(header.speaker, Speaker::Agent);
        assert_eq!(th.uuid8, "feedbeef");
        assert_eq!(th.timestamp, "2026-12-01T10:05:00Z");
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
        let (_, th) = assemble_hit(Path::new("/o"), &text, &meta, &h).unwrap();
        assert_eq!(
            th,
            TranscriptHit {
                harness: "claude-code".into(),
                profile: "main".into(),
                project: "-home-m-proj".into(),
                session_id: "sess.id".into(),
                uuid8: "0123abcd".into(),
                timestamp: "2026-12-01T10:00:00Z".into(),
                speaker: "operator".into(),
                cwd: "/home/m/proj".into(),
                file: "/o/claude-code/main/-home-m-proj/sess.id.0003.md".into(),
                start_line: 3,
                end_line: 5,
                excerpt: "x".repeat(800),
                score: 0.5,
            }
        );
        let (_, th) = assemble_hit(Path::new("/o"), &text, &SessionMeta::default(), &h).unwrap();
        assert_eq!(th.cwd, "");
    }

    #[test]
    fn parse_time_bound_accepts_the_documented_forms() {
        for (i, o) in [
            ("2026-12-01", "2026-12-01"),
            ("2026-12-01T10:00", "2026-12-01T10:00"),
            ("2026-12-01T10:00:05", "2026-12-01T10:00:05"),
            ("2026-12-01 10:00", "2026-12-01T10:00"),
            ("2026-12-01 10:00:05", "2026-12-01T10:00:05"),
            ("2026-12-01Z", "2026-12-01"),
            ("2026-12-01T10:00Z", "2026-12-01T10:00"),
            ("2026-12-01T10:00:05Z", "2026-12-01T10:00:05"),
            ("2026-12-01 10:00Z", "2026-12-01T10:00"),
            ("2026-12-01 10:00:05Z", "2026-12-01T10:00:05"),
        ] {
            assert_eq!(parse_time_bound(i).as_deref(), Ok(o), "{i}");
        }
    }

    #[test]
    fn parse_time_bound_refuses_natural_language_and_offsets() {
        for i in [
            "yesterday",
            "2026-12-01T10:00:00+02:00",
            "2026-12-01 10",
            "2026-12",
            "",
            "2026-13-01",
            "2026-12-01T25:00",
            "2026-12-01  10:00",
        ] {
            let e = parse_time_bound(i).unwrap_err();
            assert!(e.contains("YYYY-MM-DD") && e.contains("UTC"), "{i}: {e}");
        }
    }

    #[test]
    fn a_space_separated_bound_filters_like_the_t_form() {
        let mut a = args();
        a.since = Some(parse_time_bound("2026-12-01 10:00").unwrap());
        assert!(keep(&hdr("2026-12-01T10:30:00", Speaker::Agent), &a));
        assert!(!keep(&hdr("2026-12-01T09:59:00", Speaker::Agent), &a));
    }

    #[test]
    fn a_path_filtered_candidate_is_never_read() {
        let tmp = tempfile::tempdir().unwrap();
        let mut a = args();
        a.profile = Some(".claude-albert".into());
        let hits = [hit("claude-code/.claude/proj/gone.0001.md", 1, 2)];
        let o = examine(tmp.path(), &a, &hits, false);
        assert_eq!((o.unreadable_files, o.filtered_out), (0, 1));
        assert_eq!(o.profiles_seen, vec![".claude".to_string()]);
        // the same file passing the path filter is read, and counts when unreadable
        a.profile = None;
        let o = examine(tmp.path(), &a, &hits, false);
        assert_eq!((o.unreadable_files, o.filtered_out), (1, 1));
    }

    #[test]
    fn a_profile_matching_no_candidate_names_the_profiles_that_appeared() {
        let mut a = args();
        a.profile = Some("claude-albert".into());
        let mut o = outcome(0);
        o.profiles_seen = ["z", "a", "b", "c", "d", "e"].map(String::from).to_vec();
        let n = o.note(&a).unwrap();
        assert!(
            n.contains("no candidate is in profile `claude-albert`"),
            "{n}"
        );
        assert!(
            n.contains("exact config directory name such as `.claude-albert`"),
            "{n}"
        );
        assert!(n.contains("z, a, b, c, d") && !n.contains(", e"), "{n}");
        o.profiles_seen = vec!["claude-albert".into()];
        assert!(!o.note(&a).unwrap().contains("no candidate"));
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
    fn a_result_with_no_candidate_at_all_says_the_index_may_be_empty() {
        let mut a = args();
        a.limit = 3;
        let n = SearchOutcome::default().note(&a).unwrap();
        assert!(n.contains("0 of 3 hits in the nearest 0 chunks"), "{n}");
        assert!(n.contains("no chunk at all"), "{n}");
        assert!(n.contains("codescout transcripts sync"), "{n}");
        // A short result with candidates does not carry the empty-index line.
        let m = outcome(1).note(&a).unwrap();
        assert!(!m.contains("no chunk at all"), "{m}");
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
        assert!(n.contains("in the nearest 50 chunks"), "{n}");
        assert!(n.contains("profile=main"), "{n}");
        assert!(n.contains("50 chunks"), "{n}");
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
        assert!(n.contains("3 of 3 hits"), "{n}");
    }

    #[test]
    fn a_capped_pool_tells_the_caller_to_raise_the_limit() {
        let mut a = args();
        a.limit = 5;
        let mut o = outcome(1);
        o.more_unseen = true;
        let n = o.note(&a).unwrap();
        assert!(n.contains("raise --limit"), "{n}");
        assert!(n.contains("50 chunks"), "{n}");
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
        let (_, th) = assemble_hit(Path::new("/o"), &text, &SessionMeta::default(), &h).unwrap();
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
            assert!(
                assemble_hit(Path::new("/o"), &text, &m, &hit(p, 1, 2)).is_none(),
                "{p}"
            );
        }
        // a valid path but no header above the line
        assert!(assemble_hit(
            Path::new("/o"),
            "no header",
            &m,
            &hit("claude-code/main/proj/s.0001.md", 1, 1)
        )
        .is_none());
    }
}
