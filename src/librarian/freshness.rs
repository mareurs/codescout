use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Freshness {
    Fresh,
    Unknown,
    Stale,
    Superseded,
}

#[derive(Debug, Clone)]
pub struct FreshnessInputs {
    /// A `superseded_by` event exists on the artifact (up to the cutoff, for a replay). Nothing in the
    /// event model undoes a supersession, so a later event of any kind does not clear it.
    pub superseded: bool,
    /// Newest 'reviewed' event's created_at, or None if no reviewed event yet.
    pub latest_reviewed_at: Option<i64>,
    /// File mtime in ms epoch. Read only when the review or the text gives no digest.
    pub file_updated_at: i64,
    /// `content_sha256` of the newest `reviewed` event: the digest of the document's text outside its
    /// event sections when it was reviewed. `None` for a review that recorded none.
    pub reviewed_digest: Option<String>,
    /// The digest of the same text now (or at the replay's cutoff). `None` when it cannot be read.
    pub content_digest: Option<String>,
}

/// The freshness of a document. A review that recorded the text it saw is fresh while the text is
/// that text and stale once it differs: an event section written after the review, a fresh clone and
/// a replay at a past commit all leave the answer as it was. A review with no recorded text, or a
/// text that cannot be read, is judged by the times: stale when the file is newer than the review.
pub fn compute(input: FreshnessInputs) -> Freshness {
    if input.superseded {
        return Freshness::Superseded;
    }
    let Some(reviewed_at) = input.latest_reviewed_at else {
        return Freshness::Unknown;
    };
    if let (Some(reviewed), Some(now)) = (&input.reviewed_digest, &input.content_digest) {
        return if reviewed == now {
            Freshness::Fresh
        } else {
            Freshness::Stale
        };
    }
    if input.file_updated_at > reviewed_at {
        return Freshness::Stale;
    }
    Freshness::Fresh
}

/// The payload key under which a `reviewed` event records the digest of the document's text
/// outside its event sections ([`crate::librarian::text::event_text::content_digest`]).
pub const REVIEWED_DIGEST_KEY: &str = "content_sha256";

/// The digest a `reviewed` event's payload records, or `None` for a review that recorded none or a
/// value that is no string.
pub fn digest_in_payload(payload: &serde_json::Value) -> Option<String> {
    payload
        .get(REVIEWED_DIGEST_KEY)?
        .as_str()
        .map(str::to_owned)
}

/// [`digest_in_payload`] for the payload as the index stores it (JSON text); `None` also for text
/// that is no JSON.
pub fn digest_in_payload_json(payload_json: &str) -> Option<String> {
    digest_in_payload(&serde_json::from_str::<serde_json::Value>(payload_json).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> FreshnessInputs {
        FreshnessInputs {
            superseded: false,
            latest_reviewed_at: Some(100),
            file_updated_at: 50,
            reviewed_digest: None,
            content_digest: None,
        }
    }

    /// `base()` with a review that recorded the digest `reviewed` and a document whose digest is
    /// `now`, and a file mtime later than the review (as in a fresh clone).
    fn digested(reviewed: &str, now: &str) -> FreshnessInputs {
        FreshnessInputs {
            file_updated_at: 200,
            reviewed_digest: Some(reviewed.to_owned()),
            content_digest: Some(now.to_owned()),
            ..base()
        }
    }

    #[test]
    fn superseded_short_circuits() {
        let mut i = base();
        i.superseded = true;
        assert_eq!(compute(i), Freshness::Superseded);
    }

    #[test]
    fn unknown_when_no_reviewed() {
        let mut i = base();
        i.latest_reviewed_at = None;
        assert_eq!(compute(i), Freshness::Unknown);
    }

    #[test]
    fn stale_when_file_newer() {
        let mut i = base();
        i.file_updated_at = 200;
        assert_eq!(compute(i), Freshness::Stale);
    }

    #[test]
    fn fresh_when_reviewed_after_the_file_changed() {
        assert_eq!(compute(base()), Freshness::Fresh);
    }

    // mutation: compare the times first, so a later mtime (an event section's twin, or a fresh
    // clone) makes a review of unchanged text stale.
    #[test]
    fn a_review_that_recorded_the_text_is_fresh_while_the_text_is_the_same_whatever_the_mtime() {
        assert_eq!(compute(digested("aa", "aa")), Freshness::Fresh);
    }

    // mutation: compare the times only, so an edit older than the review reads fresh.
    #[test]
    fn a_review_that_recorded_the_text_is_stale_once_the_text_differs_whatever_the_mtime() {
        let mut i = digested("aa", "bb");
        i.file_updated_at = 10;
        assert_eq!(compute(i), Freshness::Stale);
    }

    #[test]
    fn a_review_with_no_digest_or_a_text_that_cannot_be_read_keeps_the_time_rule() {
        let mut legacy = digested("aa", "aa");
        legacy.reviewed_digest = None;
        assert_eq!(
            compute(legacy),
            Freshness::Stale,
            "mtime 200 is after review 100"
        );
        let mut unreadable = digested("aa", "aa");
        unreadable.content_digest = None;
        assert_eq!(compute(unreadable), Freshness::Stale);
    }

    #[test]
    fn a_digest_does_not_make_a_document_with_no_review_known() {
        let mut i = digested("aa", "aa");
        i.latest_reviewed_at = None;
        assert_eq!(compute(i), Freshness::Unknown);
    }

    #[test]
    fn the_digest_of_a_review_is_read_from_its_payload() {
        assert_eq!(
            digest_in_payload_json(r#"{"content_sha256":"ab12"}"#).as_deref(),
            Some("ab12")
        );
        assert_eq!(digest_in_payload_json("{}"), None);
        assert_eq!(digest_in_payload_json(r#"{"content_sha256":7}"#), None);
        assert_eq!(digest_in_payload_json("not json"), None);
        assert_eq!(
            digest_in_payload(&serde_json::json!({"content_sha256": "cd34"})).as_deref(),
            Some("cd34")
        );
    }
}
