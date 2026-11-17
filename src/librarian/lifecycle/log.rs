//! The entry log item: one line of an entry's status history and its one-line grammar.
//!
//! Pure string logic. A line reads `<date> <event> <actor>`, where the event is
//! `<status> created`, `<from> -> <to>` or `<status> confirmed`. [`LogItem::parse`] is the
//! inverse of [`LogItem::render`]: it returns an item only when rendering it gives the same
//! text back.

use chrono::NaiveDate;

use super::entry::parse_date;

/// The frontmatter key that holds an entry's log.
pub const KEY_LOG: &str = "log";

/// What happened to the entry's status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogEvent {
    Created { status: String },
    Changed { from: String, to: String },
    Confirmed { status: String },
}

/// One log line: when, what, and by whom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogItem {
    pub date: NaiveDate,
    pub event: LogEvent,
    pub actor: String,
}

const ARROW: &str = " -> ";
const CREATED: &str = " created";
const CONFIRMED: &str = " confirmed";

/// A status the grammar can carry: non-empty, no arrow, no trailing event word.
fn carryable(status: &str) -> bool {
    !status.is_empty()
        && !status.contains(ARROW)
        && !status.ends_with(CREATED)
        && !status.ends_with(CONFIRMED)
}

impl LogItem {
    /// The one-line text form. `None` when a status is empty, holds " -> ", or ends
    /// with " created" or " confirmed": the grammar cannot carry it.
    pub fn render(&self) -> Option<String> {
        if self.actor.is_empty() || self.actor.contains(char::is_whitespace) {
            return None;
        }
        let event = match &self.event {
            LogEvent::Created { status } if carryable(status) => format!("{status}{CREATED}"),
            LogEvent::Confirmed { status } if carryable(status) => format!("{status}{CONFIRMED}"),
            LogEvent::Changed { from, to } if carryable(from) && carryable(to) => {
                format!("{from}{ARROW}{to}")
            }
            _ => return None,
        };
        Some(format!(
            "{} {event} {}",
            self.date.format("%Y-%m-%d"),
            self.actor
        ))
    }

    /// The inverse of `render`. `None` for any other text.
    pub fn parse(text: &str) -> Option<LogItem> {
        let (date, rest) = text.split_once(' ')?;
        let (mid, actor) = rest.rsplit_once(' ')?;
        let event = if let Some(status) = mid.strip_suffix(CREATED) {
            LogEvent::Created {
                status: status.to_string(),
            }
        } else if let Some(status) = mid.strip_suffix(CONFIRMED) {
            LogEvent::Confirmed {
                status: status.to_string(),
            }
        } else {
            let (from, to) = mid.split_once(ARROW)?;
            LogEvent::Changed {
                from: from.to_string(),
                to: to.to_string(),
            }
        };
        let item = LogItem {
            date: parse_date(date)?,
            event,
            actor: actor.to_string(),
        };
        (item.render().as_deref() == Some(text)).then_some(item)
    }

    /// The status the entry has after this item.
    pub fn status_after(&self) -> &str {
        match &self.event {
            LogEvent::Created { status } | LogEvent::Confirmed { status } => status,
            LogEvent::Changed { to, .. } => to,
        }
    }
}

/// `actor` as one token: every whitespace run becomes `_`; an empty result is
/// `codescout:anonymous`.
pub fn actor_token(actor: &str) -> String {
    let token = actor.split_whitespace().collect::<Vec<_>>().join("_");
    if token.is_empty() {
        "codescout:anonymous".to_string()
    } else {
        token
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::testkit::d;

    fn item(event: LogEvent) -> LogItem {
        LogItem {
            date: d("2026-11-17"),
            event,
            actor: "codescout:abc".into(),
        }
    }

    #[test]
    fn each_event_renders_its_exact_line_and_parses_back() {
        let cases = [
            (
                LogEvent::Created {
                    status: "open".into(),
                },
                "2026-11-17 open created codescout:abc",
            ),
            (
                LogEvent::Changed {
                    from: "open".into(),
                    to: "known".into(),
                },
                "2026-11-17 open -> known codescout:abc",
            ),
            (
                LogEvent::Confirmed {
                    status: "known".into(),
                },
                "2026-11-17 known confirmed codescout:abc",
            ),
        ];
        for (event, line) in cases {
            let it = item(event);
            assert_eq!(it.render().as_deref(), Some(line));
            assert_eq!(LogItem::parse(line), Some(it));
        }
    }

    #[test]
    fn a_status_with_a_space_round_trips() {
        let it = item(LogEvent::Changed {
            from: "in review".into(),
            to: "wont fix".into(),
        });
        let line = it.render().unwrap();
        assert_eq!(line, "2026-11-17 in review -> wont fix codescout:abc");
        assert_eq!(LogItem::parse(&line), Some(it));
    }

    #[test]
    fn a_status_the_grammar_cannot_carry_does_not_render() {
        for status in ["", "a -> b", "x created", "x confirmed"] {
            assert_eq!(
                item(LogEvent::Created {
                    status: status.into()
                })
                .render(),
                None,
                "{status:?}"
            );
            assert_eq!(
                item(LogEvent::Changed {
                    from: "open".into(),
                    to: status.into()
                })
                .render(),
                None,
                "{status:?}"
            );
        }
    }

    #[test]
    fn other_text_does_not_parse() {
        for text in [
            "",
            "2026-11-17",
            "2026-11-17 open created",
            "2026-13-01 open created codescout:abc",
            "open created codescout:abc",
            "2026-11-17 a -> b -> c codescout:abc",
            "2026-11-17 open closed codescout:abc",
            "2026-11-17  created codescout:abc",
        ] {
            assert_eq!(LogItem::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn status_after_is_the_last_status_of_each_event() {
        assert_eq!(
            item(LogEvent::Created {
                status: "open".into()
            })
            .status_after(),
            "open"
        );
        assert_eq!(
            item(LogEvent::Changed {
                from: "open".into(),
                to: "known".into()
            })
            .status_after(),
            "known"
        );
        assert_eq!(
            item(LogEvent::Confirmed {
                status: "known".into()
            })
            .status_after(),
            "known"
        );
    }

    #[test]
    fn an_actor_is_one_token() {
        assert_eq!(actor_token("codescout:abc"), "codescout:abc");
        assert_eq!(actor_token("codescout: a  b"), "codescout:_a_b");
        assert_eq!(actor_token(" \t"), "codescout:anonymous");
    }
}
