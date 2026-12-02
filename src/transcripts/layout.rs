//! Where transcript text lives, and the strict turn header.

use super::{Speaker, Turn, HARNESS};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// At most this many turns go into one segment file.
pub const TURNS_PER_SEGMENT: usize = 200;

/// `<out>/claude-code/<profile>/<project>/<session-id>.<NNNN>.md`; `n` is 1-based.
pub fn segment_path(
    out: &Path,
    profile: &str,
    project: &str,
    session_id: &str,
    n: usize,
) -> PathBuf {
    out.join(HARNESS)
        .join(profile)
        .join(project)
        .join(format!("{session_id}.{n:04}.md"))
}

/// `<out>/.meta/claude-code/<profile>/<project>/<session-id>.json`.
pub fn meta_path(out: &Path, profile: &str, project: &str, session_id: &str) -> PathBuf {
    out.join(".meta")
        .join(HARNESS)
        .join(profile)
        .join(project)
        .join(format!("{session_id}.json"))
}

/// The turn as written to a segment: header, blank line, text, blank line.
pub fn render_turn(t: &Turn) -> String {
    let ts: String = t.timestamp.chars().take(19).collect();
    let uuid8: String = t.uuid.chars().take(8).collect();
    // A text line in header form is indented, so the text can never fake a header.
    let text = t
        .text
        .split('\n')
        .map(|l| {
            if parse_header(l).is_some() {
                format!("  {l}")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("## {ts} {} {uuid8}\n\n{text}\n\n", t.speaker.as_str())
}

/// A parsed turn header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub timestamp: String,
    pub speaker: Speaker,
    pub uuid8: String,
}

/// Strict match of `## <YYYY-MM-DDTHH:MM:SS> <operator|agent> <8 lowercase hex>`.
pub fn parse_header(line: &str) -> Option<Header> {
    let rest = line.strip_prefix("## ")?;
    let mut parts = rest.split(' ');
    let (ts, sp, id) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let b = ts.as_bytes();
    let shape_ok = b.len() == 19
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        });
    if !shape_ok {
        return None;
    }
    let speaker = match sp {
        "operator" => Speaker::Operator,
        "agent" => Speaker::Agent,
        _ => return None,
    };
    if id.len() != 8 || !id.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    Some(Header {
        timestamp: ts.to_string(),
        speaker,
        uuid8: id.to_string(),
    })
}

/// The nearest strict header at or above 1-based `line`.
pub fn header_above(file_text: &str, line: usize) -> Option<Header> {
    let lines: Vec<&str> = file_text.lines().collect();
    let top = line.min(lines.len());
    lines[..top].iter().rev().find_map(|l| parse_header(l))
}

/// Per-session sidecar: where ingest left off.
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
pub struct SessionMeta {
    pub harness: String,
    pub profile: String,
    pub project: String,
    pub session_id: String,
    pub cwd: String,
    pub git_branch: String,
    pub first_ts: String,
    pub last_ts: String,
    pub source_path: String,
    pub source_offset: u64,
    pub turns: usize,
    pub segments: usize,
    /// Byte length of the last segment after the last completed sync.
    #[serde(default)]
    pub last_segment_len: u64,
    /// Full uuids of the turns already written.
    pub seen_uuids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcripts::{Speaker, Turn};
    use std::path::Path;

    fn turn(text: &str) -> Turn {
        Turn {
            uuid: "0123abcd-4567-89ef-0123-456789abcdef".into(),
            timestamp: "2026-12-01T21:03:48.268Z".into(),
            speaker: Speaker::Agent,
            cwd: "/w".into(),
            git_branch: "main".into(),
            text: text.into(),
        }
    }

    #[test]
    fn segment_path_is_four_digits_from_0001() {
        let p = segment_path(Path::new("/out"), "main", "proj", "sess", 1);
        assert_eq!(p, Path::new("/out/claude-code/main/proj/sess.0001.md"));
        let p = segment_path(Path::new("/out"), "main", "proj", "sess", 12);
        assert!(p.ends_with("sess.0012.md"));
        assert_eq!(
            meta_path(Path::new("/out"), "main", "proj", "sess"),
            Path::new("/out/.meta/claude-code/main/proj/sess.json")
        );
    }

    #[test]
    fn a_text_line_in_header_form_cannot_fake_a_header() {
        let fake = "## 2030-01-01T00:00:00 operator deadbeef";
        let r = render_turn(&turn(&format!("before\n{fake}\nafter")));
        let line = r.lines().position(|l| l.contains("deadbeef")).unwrap() + 1;
        let h = header_above(&r, line).unwrap();
        assert_eq!(h.uuid8, "0123abcd");
        assert_eq!(h.timestamp, "2026-12-01T21:03:48");
        assert!(r.contains(&format!("\n  {fake}\n")), "{r}");
    }

    #[test]
    fn render_then_parse_header_round_trips() {
        let r = render_turn(&turn("hello"));
        assert_eq!(r, "## 2026-12-01T21:03:48 agent 0123abcd\n\nhello\n\n");
        let h = parse_header(r.lines().next().unwrap()).unwrap();
        assert_eq!(h.timestamp, "2026-12-01T21:03:48");
        assert_eq!(h.speaker, Speaker::Agent);
        assert_eq!(h.uuid8, "0123abcd");
    }

    #[test]
    fn parse_header_rejects_a_markdown_heading_that_is_not_a_header() {
        assert!(parse_header("## Overview").is_none());
        assert!(parse_header("## 2026-12-01 operator x").is_none());
        assert!(parse_header("## 2026-12-01T21:03:48 agent 0123ABCD").is_none());
        assert!(parse_header("## 2026-12-01T21:03:48 agent 0123abcd9").is_none());
    }

    #[test]
    fn header_above_finds_the_nearest_header_for_a_line_in_a_long_turn() {
        let mut text = render_turn(&turn("first"));
        let mut body = String::from("## Notes\n");
        for i in 0..50 {
            body.push_str(&format!("line {i}\n"));
        }
        let mut t2 = turn(&body);
        t2.uuid = "feedbeef-0000".into();
        text.push_str(&render_turn(&t2));
        let second_header_line = text.lines().position(|l| l.contains("feedbeef")).unwrap() + 1;
        let h = header_above(&text, second_header_line + 40).unwrap();
        assert_eq!(h.uuid8, "feedbeef");
        let h = header_above(&text, second_header_line).unwrap();
        assert_eq!(h.uuid8, "feedbeef");
        assert_eq!(header_above(&text, 1).unwrap().uuid8, "0123abcd");
        assert!(header_above("no header\nhere", 2).is_none());
    }

    #[test]
    fn session_meta_round_trips_through_json() {
        let m = SessionMeta {
            harness: "claude-code".into(),
            profile: "main".into(),
            source_offset: 42,
            turns: 3,
            seen_uuids: vec!["a-b".into()],
            ..Default::default()
        };
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<SessionMeta>(&s).unwrap(), m);
        let old = r#"{"harness":"h","profile":"p","project":"q","session_id":"s","cwd":"","git_branch":"","first_ts":"","last_ts":"","source_path":"","source_offset":5,"turns":1,"segments":1,"seen_uuids":["u"]}"#;
        let m = serde_json::from_str::<SessionMeta>(old).unwrap();
        assert_eq!(m.last_segment_len, 0);
        assert_eq!(m.source_offset, 5);
    }
}
