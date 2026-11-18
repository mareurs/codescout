//! How `memory(action="recall")` shows one hit: a snippet that carries
//! information, and one timestamp format.

/// Longest snippet, in characters.
const SNIPPET_CHARS: usize = 160;

/// A one-line snippet of `content` for a recall hit.
///
/// It skips markdown headings, because the hit already carries the title.
/// It prefers the line that shares most words with `query`. With no such line,
/// it takes the first line that is not a heading.
pub(super) fn snippet(content: &str, query: &str) -> String {
    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(str::to_lowercase)
        .collect();
    let is_heading = |l: &str| l.starts_with('#');
    let body: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_heading(l) && *l != "---")
        .collect();
    let overlap = |l: &str| {
        let low = l.to_lowercase();
        words.iter().filter(|w| low.contains(w.as_str())).count()
    };
    let best = body
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|(i, l)| (overlap(l), std::cmp::Reverse(*i)))
        .map(|(_, l)| l);
    let line = match best {
        Some(l) => l,
        None => content
            .lines()
            .map(|l| l.trim().trim_start_matches('#').trim())
            .find(|l| !l.is_empty())
            .unwrap_or(""),
    };
    if line.chars().count() > SNIPPET_CHARS {
        let cut: String = line.chars().take(SNIPPET_CHARS).collect();
        format!("{cut}...")
    } else {
        line.to_string()
    }
}

/// `raw` as RFC 3339 UTC, whatever form the store holds it in.
///
/// The store holds epoch seconds, plain dates and RFC 3339 text. An
/// unrecognised value stays as it is.
pub(super) fn display_time(raw: &str) -> String {
    use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
    let raw = raw.trim();
    let utc = |t: DateTime<Utc>| t.to_rfc3339_opts(SecondsFormat::Secs, true);
    if !raw.is_empty() && raw.len() <= 11 && raw.bytes().all(|b| b.is_ascii_digit()) {
        if let Some(t) = raw
            .parse::<i64>()
            .ok()
            .and_then(|s| DateTime::from_timestamp(s, 0))
        {
            return utc(t);
        }
    }
    if let Ok(t) = DateTime::parse_from_rfc3339(raw) {
        return utc(t.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return format!("{d}T00:00:00Z");
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_skips_a_leading_heading() {
        assert_eq!(
            snippet("# Title\n\nbody text here", "zzz"),
            "body text here"
        );
    }

    #[test]
    fn snippet_prefers_the_line_that_shares_words_with_the_query() {
        let c = "intro line\nthe approval was asked twice\nother";
        assert_eq!(snippet(c, "approval asked"), "the approval was asked twice");
    }

    #[test]
    fn snippet_of_heading_only_content_is_the_heading_text() {
        assert_eq!(snippet("# Open-bug triage", "bugs"), "Open-bug triage");
    }

    #[test]
    fn snippet_cuts_long_multibyte_text_on_a_character_boundary() {
        let long = "é".repeat(400);
        let s = snippet(&long, "q");
        assert!(s.ends_with("..."), "{s}");
        assert_eq!(s.chars().count(), SNIPPET_CHARS + 3);
    }

    #[test]
    fn display_time_turns_epoch_seconds_into_rfc3339() {
        assert_eq!(display_time("1700000000"), "2023-11-14T22:13:20Z");
        assert_eq!(display_time("0000000000"), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn display_time_turns_a_plain_date_into_rfc3339() {
        assert_eq!(display_time("2026-01-01"), "2026-01-01T00:00:00Z");
    }

    #[test]
    fn display_time_normalises_an_offset_to_utc() {
        assert_eq!(
            display_time("2026-01-01T02:00:00+02:00"),
            "2026-01-01T00:00:00Z"
        );
    }

    #[test]
    fn display_time_leaves_an_unknown_value_alone() {
        assert_eq!(display_time("last tuesday"), "last tuesday");
    }
}
