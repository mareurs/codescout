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
    /// The workspace root of `moved`, when the active project was a non-root member of a
    /// workspace. Additive: older releases omit or ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_workspace: Option<String>,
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

    fn projects_phrase(&self, now: Option<&Path>) -> Option<(&Moved, Option<String>, String)> {
        let moved = self.moved.as_ref()?;
        let now = now.map(|root| root.display().to_string());
        let projects = match (moved, &now) {
            (Moved::To(was), Some(now)) => format!("was {was} and is {now} now"),
            (Moved::To(was), None) => format!("was {was} and can be another one now"),
            (Moved::NotKnown, Some(now)) => format!("can have been another one and is {now} now"),
            (Moved::NotKnown, None) => "can be another one now".to_string(),
        };
        Some((moved, now, projects))
    }

    /// Why a call in the default project is not run, and the way on. `None`: the default project
    /// is where the agent left it. `now` is that of the server that took over; the launcher does
    /// not know it.
    pub(crate) fn refusal(&self, now: Option<&Path>) -> Option<(String, String)> {
        let (moved, now, projects) = self.projects_phrase(now)?;
        let way = match (moved, now) {
            (Moved::To(was), Some(now)) => format!(
                "path=\"{was}\") to go on there, or path=\"{now}\" to stay, then repeat the \
                 call."
            ),
            (Moved::To(was), None) => {
                format!("path=\"{was}\") to go on there, then repeat the call.")
            }
            (Moved::NotKnown, Some(now)) => format!(
                "path=\"{now}\") to stay, or with the path of the project you worked in, then \
                 repeat the call."
            ),
            (Moved::NotKnown, None) => {
                "path=\"<the project you worked in>\"), then repeat the call.".to_string()
            }
        };
        Some((
            format!(
                "{}. The active project {projects}, so this call was not run.",
                self.what_happened()
            ),
            format!("Call workspace(action=\"activate\", {way}"),
        ))
    }

    /// [`Self::refusal`] for a subagent without its own root: tells it to pin with `workspace=`
    /// instead of calling `workspace(action="activate", ...)`, which cannot focus a workspace
    /// member and must not move the server's default project.
    pub(crate) fn subagent_refusal(&self, now: Option<&Path>) -> Option<(String, String)> {
        let (moved, now, projects) = self.projects_phrase(now)?;
        let way = match (moved, now) {
            (Moved::To(was), Some(now)) => format!(
                "Repeat the call with workspace=\"{was}\" to go on there, or workspace=\"{now}\" \
                 to use the start project."
            ),
            (Moved::To(was), None) => {
                format!("Repeat the call with workspace=\"{was}\" to go on there.")
            }
            (Moved::NotKnown, Some(now)) => format!(
                "Repeat the call with workspace=\"{now}\" to use it, or with workspace=\"<the \
                 project you worked in>\"."
            ),
            (Moved::NotKnown, None) => {
                "Repeat the call with workspace=\"<the project you worked in>\".".to_string()
            }
        };
        Some((
            format!(
                "{}. The active project {projects}, so this call was not run.",
                self.what_happened()
            ),
            way,
        ))
    }

    /// Why activating a non-absolute path (bare id or relative path) or passing a non-absolute
    /// `workspace=` pin is refused while the default project is lost: either would resolve against
    /// the start workspace or cwd instead of the workspace the agent worked in.
    pub(crate) fn non_absolute_path_refusal(
        &self,
        path: &str,
        now: Option<&Path>,
        is_subagent: bool,
        is_pin: bool,
    ) -> Option<(String, String)> {
        let (moved, now, projects) = self.projects_phrase(now)?;
        let shown = crate::agent::bounded_for_message(path);
        let rejected = if is_pin {
            format!("workspace=\"{shown}\"")
        } else {
            format!("activating \"{shown}\"")
        };
        let hint = if is_subagent {
            match (moved, now) {
                (Moved::To(was), Some(now)) => format!(
                    "Pass an absolute path, or repeat your tool calls with workspace=\"{was}\" to \
                     go on there or workspace=\"{now}\" for the start project."
                ),
                (Moved::To(was), None) => format!(
                    "Pass an absolute path, or repeat your tool calls with workspace=\"{was}\" to \
                     go on there."
                ),
                (Moved::NotKnown, Some(now)) => format!(
                    "Pass an absolute path, or repeat your tool calls with workspace=\"{now}\" or \
                     workspace=\"<the project you worked in>\"."
                ),
                (Moved::NotKnown, None) => {
                    "Pass an absolute path, or repeat your tool calls with workspace=\"<the \
                     project you worked in>\"."
                        .to_string()
                }
            }
        } else {
            let way = match (moved, now) {
                (Moved::To(was), Some(now)) => {
                    format!("path=\"{was}\") to go on there, or path=\"{now}\" to stay.")
                }
                (Moved::To(was), None) => format!("path=\"{was}\") to go on there."),
                (Moved::NotKnown, Some(now)) => format!(
                    "path=\"{now}\") to stay, or pass the full path of the project you worked in."
                ),
                (Moved::NotKnown, None) => {
                    "path=\"<the full path of the project you worked in>\").".to_string()
                }
            };
            format!("Call workspace(action=\"activate\", {way}")
        };
        Some((
            format!(
                "{}. The active project {projects}, so {rejected} was refused (only an absolute \
                 path is accepted while the project is lost).",
                self.what_happened()
            ),
            hint,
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
            moved_workspace: None,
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
                TookOver {
                    died_at: DIED_AT,
                    served_before: false,
                    moved: Some(Moved::to(Path::new("/b/api"))),
                    moved_workspace: Some("/b".to_string()),
                },
                json!({
                    "died_at": DIED_AT,
                    "served_before": false,
                    "moved": {"to": "/b/api"},
                    "moved_workspace": "/b"
                }),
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

    #[test]
    fn a_subagent_refusal_names_workspace_pin_instead_of_activate() {
        let was = Some(Moved::To("/a/sub".into()));
        for (word, now, expected) in [
            (
                after(false, was.clone()),
                Some("/a"),
                "Repeat the call with workspace=\"/a/sub\" to go on there, or workspace=\"/a\" \
                 to use the start project.",
            ),
            (
                after(false, was),
                None,
                "Repeat the call with workspace=\"/a/sub\" to go on there.",
            ),
            (
                after(false, Some(Moved::NotKnown)),
                Some("/a"),
                "Repeat the call with workspace=\"/a\" to use it, or with workspace=\"<the \
                 project you worked in>\".",
            ),
            (
                after(false, Some(Moved::NotKnown)),
                None,
                "Repeat the call with workspace=\"<the project you worked in>\".",
            ),
        ] {
            let (error, hint) = word.subagent_refusal(now.map(Path::new)).unwrap();
            assert!(error.contains("so this call was not run."), "{error}");
            assert_eq!(hint, expected);
            assert!(!hint.contains("action=\"activate\""), "{hint}");
        }
        assert_eq!(
            after(false, None).subagent_refusal(Some(Path::new("/a"))),
            None
        );
    }

    #[test]
    fn a_non_absolute_path_refusal_names_the_path_and_the_full_path() {
        let was = Some(Moved::To("/b/api".into()));
        let (error, hint) = after(false, was.clone())
            .non_absolute_path_refusal("./api", Some(Path::new("/a")), false, false)
            .unwrap();
        assert!(
            error.contains("activating \"./api\" was refused"),
            "{error}"
        );
        assert_eq!(
            hint,
            "Call workspace(action=\"activate\", path=\"/b/api\") to go on there, or \
             path=\"/a\" to stay."
        );
        let (pin_err, _) = after(false, was.clone())
            .non_absolute_path_refusal(".", Some(Path::new("/a")), false, true)
            .unwrap();
        assert!(pin_err.contains("workspace=\".\" was refused"), "{pin_err}");
        let (sub_err, sub_hint) = after(false, was)
            .non_absolute_path_refusal(".", Some(Path::new("/a")), true, false)
            .unwrap();
        assert!(
            sub_err.contains("activating \".\" was refused"),
            "{sub_err}"
        );
        assert!(sub_hint.contains("workspace=\"/b/api\""), "{sub_hint}");
        assert!(!sub_hint.contains("action=\"activate\""), "{sub_hint}");
        let (_, not_known_hint) = after(false, Some(Moved::NotKnown))
            .non_absolute_path_refusal("api", Some(Path::new("/a")), false, false)
            .unwrap();
        assert!(
            not_known_hint.contains("path=\"/a\") to stay"),
            "{not_known_hint}"
        );
        assert!(not_known_hint.contains("full path"), "{not_known_hint}");
        assert_eq!(
            after(false, None).non_absolute_path_refusal(
                "api",
                Some(Path::new("/a")),
                false,
                false
            ),
            None
        );
    }
}
