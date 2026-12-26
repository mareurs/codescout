//! What the launcher tells the server that takes over after another one died, before a line of the
//! client reaches it, and the words by which both sides tell the agent.
//!
//! The request is a contract between versions: a later release may add to it and not change it. A
//! server that does not know it answers with an error, and serves all the same.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The private method of the request. Its parameters are a [`TookOver`]; any result means that the
/// server took them in.
pub const TOOK_OVER: &str = "codescout/tookOver";

/// Where the default project of a server is, when it is not the one that the server started with.
/// A server writes it into its slot, and the launcher hands on what the slot of a dead one said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moved {
    To(String),
    NotKnown,
}

impl Moved {
    pub fn to(root: &Path) -> Self {
        root.to_str()
            .map_or(Self::NotKnown, |root| Self::To(root.to_string()))
    }
}

/// The parameters of [`TOOK_OVER`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TookOver {
    /// When the other server died. Unix seconds.
    pub died_at: i64,
    /// The server that takes over served before the swap that brought the dead one.
    #[serde(default)]
    pub served_before: bool,
    /// Where the default project of the agent was. `None`: the one that each server starts with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Moved>,
}

impl TookOver {
    fn what_happened(&self) -> String {
        let then = if self.served_before {
            "the server from before the swap serves again"
        } else {
            "was started again"
        };
        let at = local_hour_minute(self.died_at);
        format!("codescout ended unexpectedly at {at} and {then}")
    }

    /// What the first tool result of the server that took over ends with. `sha` is its build.
    pub(crate) fn line(&self, sha: &str) -> String {
        format!(
            "{}, now {sha}; handles (@cmd_, @tool_, @bg_, @file_, @ack_) and write approvals of \
             the ended server are gone.",
            self.what_happened()
        )
    }

    /// Why a call in the default project is not run, and the way on. `None`: the default project
    /// is where the agent left it. `now` is that of the server that took over; the launcher does
    /// not know it.
    pub(crate) fn refusal(&self, now: Option<&Path>) -> Option<(String, String)> {
        let now = now.map(|root| root.display().to_string());
        let (projects, way) = match (self.moved.as_ref()?, now) {
            (Moved::To(was), Some(now)) => (
                format!("was {was} and is {now} now"),
                format!(
                    "path=\"{was}\") to go on there, or path=\"{now}\" to stay, then repeat the \
                     call."
                ),
            ),
            (Moved::To(was), None) => (
                format!("was {was} and can be another one now"),
                format!("path=\"{was}\") to go on there, then repeat the call."),
            ),
            (Moved::NotKnown, Some(now)) => (
                format!("can have been another one and is {now} now"),
                format!(
                    "path=\"{now}\") to stay, or with the path of the project you worked in, then \
                     repeat the call."
                ),
            ),
            (Moved::NotKnown, None) => (
                "can be another one now".to_string(),
                "path=\"<the project you worked in>\"), then repeat the call.".to_string(),
            ),
        };
        Some((
            format!(
                "{}. The active project {projects}, so this call was not run.",
                self.what_happened()
            ),
            format!("Call workspace(action=\"activate\", {way}"),
        ))
    }
}

pub(crate) fn local_hour_minute(unix_seconds: i64) -> String {
    let at = chrono::DateTime::from_timestamp(unix_seconds, 0).unwrap_or_default();
    at.with_timezone(&chrono::Local).format("%H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DIED_AT: i64 = 1_700_000_000;

    fn after(served_before: bool, moved: Option<Moved>) -> TookOver {
        TookOver {
            died_at: DIED_AT,
            served_before,
            moved,
        }
    }

    /// Other versions read and write these bytes.
    #[test]
    fn the_request_keeps_its_form() {
        for (word, form) in [
            (
                after(false, None),
                json!({"died_at": DIED_AT, "served_before": false}),
            ),
            (
                after(true, Some(Moved::to(Path::new("/b")))),
                json!({"died_at": DIED_AT, "served_before": true, "moved": {"to": "/b"}}),
            ),
            (
                after(false, Some(Moved::NotKnown)),
                json!({"died_at": DIED_AT, "served_before": false, "moved": "not_known"}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&word).unwrap(), form);
            assert_eq!(serde_json::from_value::<TookOver>(form).unwrap(), word);
        }
        // What a later release adds does no harm.
        let more = json!({"died_at": DIED_AT, "more": 1});
        let read: TookOver = serde_json::from_value(more).unwrap();
        assert_eq!(read, after(false, None));
    }

    #[test]
    fn a_refusal_names_what_is_known_and_the_way_on() {
        let at = local_hour_minute(DIED_AT);
        let was = Some(Moved::To("/b".into()));
        let refusal = |word: TookOver, now: Option<&str>| {
            let (error, hint) = word.refusal(now.map(Path::new)).unwrap();
            format!("{error} {hint}")
        };
        assert_eq!(
            refusal(after(false, was.clone()), Some("/a")),
            format!(
                "codescout ended unexpectedly at {at} and was started again. The active project \
                 was /b and is /a now, so this call was not run. Call \
                 workspace(action=\"activate\", path=\"/b\") to go on there, or path=\"/a\" to \
                 stay, then repeat the call."
            )
        );
        let launcher = refusal(after(false, was), None);
        assert!(
            launcher.contains("was /b and can be another one now"),
            "{launcher}"
        );
        let not_known = refusal(after(true, Some(Moved::NotKnown)), Some("/a"));
        assert!(
            not_known.contains("the server from before the swap serves again"),
            "{not_known}"
        );
        assert!(not_known.contains("is /a now"), "{not_known}");
        assert!(not_known.contains("path=\"/a\") to stay"), "{not_known}");
        assert_eq!(after(false, None).refusal(Some(Path::new("/a"))), None);
    }
}
