//! The entry log item: one line of an entry's status history and its one-line grammar.
//!
//! Pure string logic. A line reads `<date> <event> <actor>`, where the event is
//! `<status> created`, `<from> -> <to>`, `<status> confirmed` or `edited:<field>`. [`LogItem::parse`] is the
//! inverse of [`LogItem::render`]: it returns an item only when rendering it gives the same
//! text back. A status is not empty and holds no `->`, no newline and no leading or trailing
//! whitespace, so ` -> ` is always the change marker and `render` is injective.

use chrono::{Datelike, NaiveDate};

use super::entry::parse_date;

/// The frontmatter key that holds an entry's log.
pub const KEY_LOG: &str = "log";

/// What happened to the entry: its status was set, or a field of it was edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogEvent {
    Created {
        status: String,
    },
    Changed {
        from: String,
        to: String,
    },
    Confirmed {
        status: String,
    },
    /// A field (`title`, `revisit_by`, `valid` or a declared field) now has another value. The
    /// item names the field, not the value, and says nothing about the status.
    Edited {
        field: String,
    },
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
/// The start of an edit event. The event is one token, so it never holds a space and no status
/// event (each ends in a word after a space) can read as it.
const EDITED: &str = "edited:";

/// The rule a status word obeys to be carried by the grammar, as a schema error names it.
pub(super) const CARRYABLE_RULE: &str =
    "a status word is not empty, has no `->`, no leading or trailing whitespace and no newline";

/// A status the grammar can carry: non-empty, no `->` anywhere, no leading or trailing
/// whitespace and no newline. With those rules a line has exactly one reading: ` -> ` marks a
/// change, and a status never holds the arrow, so no status can pose as an event word or a
/// separator, and a line never spans two lines. `parse_schema` refuses a declared status word
/// that fails this, so an entry's status is always one the log can carry.
pub(super) fn carryable(status: &str) -> bool {
    !status.is_empty()
        && !status.contains("->")
        && !status.contains('\n')
        && status == status.trim()
}

impl LogItem {
    /// The one-line text form. `None` when a status is empty, contains "->" or a newline, or has
    /// leading or trailing whitespace; when the actor is empty or holds whitespace; or when the
    /// date's year is outside 0..=9999: the grammar cannot carry them.
    pub fn render(&self) -> Option<String> {
        if self.actor.is_empty()
            || self.actor.contains(char::is_whitespace)
            || !(0..=9999).contains(&self.date.year())
        {
            return None;
        }
        let event = match &self.event {
            LogEvent::Created { status } if carryable(status) => format!("{status}{CREATED}"),
            LogEvent::Confirmed { status } if carryable(status) => format!("{status}{CONFIRMED}"),
            LogEvent::Changed { from, to } if carryable(from) && carryable(to) => {
                format!("{from}{ARROW}{to}")
            }
            LogEvent::Edited { field }
                if !field.is_empty() && !field.contains(char::is_whitespace) =>
            {
                format!("{EDITED}{field}")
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
        let event = if let Some((from, to)) = mid.split_once(ARROW) {
            LogEvent::Changed {
                from: from.to_string(),
                to: to.to_string(),
            }
        } else if let Some(status) = mid.strip_suffix(CREATED) {
            LogEvent::Created {
                status: status.to_string(),
            }
        } else if let Some(field) = mid.strip_prefix(EDITED) {
            LogEvent::Edited {
                field: field.to_string(),
            }
        } else {
            LogEvent::Confirmed {
                status: mid.strip_suffix(CONFIRMED)?.to_string(),
            }
        };
        let item = LogItem {
            date: parse_date(date)?,
            event,
            actor: actor.to_string(),
        };
        (item.render().as_deref() == Some(text)).then_some(item)
    }

    /// The status the entry has after this item; `None` for an edit, which leaves the status as
    /// the item before it had it.
    pub fn status_after(&self) -> Option<&str> {
        match &self.event {
            LogEvent::Created { status } | LogEvent::Confirmed { status } => Some(status),
            LogEvent::Changed { to, .. } => Some(to),
            LogEvent::Edited { .. } => None,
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

/// A one-line complaint when `log` ends at a status other than `status` (the
/// entry's status was edited by hand, or the log is stale); `None` when the log
/// holds no status or agrees. An edit does not count: the status is the last one an item sets.
pub fn log_disagreement(status: &str, log: &[LogItem]) -> Option<String> {
    let logged = log.iter().rev().find_map(LogItem::status_after)?;
    (logged != status).then(|| format!("the log ends at {logged:?} but the status is {status:?}"))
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
        for status in ["", "a -> b", "a->b", "->", " x", "x ", "x\t", "x\ny"] {
            let s = || status.to_string();
            let bad = [
                LogEvent::Created { status: s() },
                LogEvent::Confirmed { status: s() },
                LogEvent::Changed {
                    from: "open".into(),
                    to: s(),
                },
                LogEvent::Changed {
                    from: s(),
                    to: "open".into(),
                },
            ];
            for event in bad {
                assert_eq!(item(event.clone()).render(), None, "{status:?} {event:?}");
            }
        }
    }

    #[test]
    fn an_actor_or_a_date_the_grammar_cannot_carry_does_not_render() {
        for actor in ["a b", ""] {
            let it = LogItem {
                actor: actor.into(),
                ..item(LogEvent::Created {
                    status: "open".into(),
                })
            };
            assert_eq!(it.render(), None, "{actor:?}");
        }
        let it = LogItem {
            date: NaiveDate::from_ymd_opt(10000, 1, 1).unwrap(),
            ..item(LogEvent::Created {
                status: "open".into(),
            })
        };
        assert_eq!(it.render(), None);
    }

    #[test]
    fn a_transition_to_a_status_named_like_an_event_word_round_trips() {
        for (from, to) in [
            ("open", "created"),
            ("open", "confirmed"),
            ("created", "confirmed"),
        ] {
            let it = item(LogEvent::Changed {
                from: from.into(),
                to: to.into(),
            });
            let line = it.render().unwrap();
            assert_eq!(LogItem::parse(&line).as_ref(), Some(&it), "{line}");
            assert_eq!(it.status_after(), Some(to));
        }
    }

    #[test]
    fn render_implies_parse_over_a_status_alphabet() {
        let alphabet = [
            "open",
            "created",
            "confirmed",
            "in review",
            "a ->",
            "-> b",
            " x",
            "x ",
        ];
        let mut items = Vec::new();
        for a in alphabet {
            items.push(item(LogEvent::Created { status: a.into() }));
            items.push(item(LogEvent::Confirmed { status: a.into() }));
            for b in alphabet {
                items.push(item(LogEvent::Changed {
                    from: a.into(),
                    to: b.into(),
                }));
            }
        }
        let mut rendered = 0;
        for it in items {
            if let Some(t) = it.render() {
                rendered += 1;
                assert_eq!(LogItem::parse(&t).as_ref(), Some(&it), "{t:?}");
            }
        }
        assert!(rendered > 0);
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
            Some("open")
        );
        assert_eq!(
            item(LogEvent::Changed {
                from: "open".into(),
                to: "known".into()
            })
            .status_after(),
            Some("known")
        );
        assert_eq!(
            item(LogEvent::Confirmed {
                status: "known".into()
            })
            .status_after(),
            Some("known")
        );
    }

    #[test]
    fn an_actor_is_one_token() {
        assert_eq!(actor_token("codescout:abc"), "codescout:abc");
        assert_eq!(actor_token("codescout: a  b"), "codescout:_a_b");
        assert_eq!(actor_token(" \t"), "codescout:anonymous");
    }

    #[test]
    fn an_edit_renders_as_edited_colon_field_and_parses_back() {
        for field in [
            "confidence",
            "revisit_by",
            "created",
            "confirmed",
            "a->b",
            "in:out",
        ] {
            let it = item(LogEvent::Edited {
                field: field.into(),
            });
            let line = it.render().unwrap();
            assert_eq!(line, format!("2026-11-17 edited:{field} codescout:abc"));
            assert_eq!(LogItem::parse(&line).as_ref(), Some(&it), "{line}");
        }
    }

    #[test]
    fn a_field_name_the_grammar_cannot_carry_does_not_render() {
        for field in ["", "a b", "a\tb", "a\nb", " x", "x "] {
            let it = item(LogEvent::Edited {
                field: field.into(),
            });
            assert_eq!(it.render(), None, "{field:?}");
        }
    }

    #[test]
    fn an_edit_has_no_status_and_does_not_move_the_status_the_log_ends_at() {
        let edit = item(LogEvent::Edited {
            field: "confidence".into(),
        });
        assert_eq!(edit.status_after(), None);
        let mut log = known_log();
        log.push(edit);
        assert_eq!(log_disagreement("known", &log), None);
        assert_eq!(
            log_disagreement("fixed", &log).as_deref(),
            Some("the log ends at \"known\" but the status is \"fixed\"")
        );
        // A log of edits alone says nothing about the status.
        let only = vec![item(LogEvent::Edited {
            field: "title".into(),
        })];
        assert_eq!(log_disagreement("open", &only), None);
    }

    #[test]
    fn text_that_only_looks_like_an_edit_does_not_parse() {
        for text in [
            "2026-11-17 edited: codescout:abc",
            "2026-11-17 edited codescout:abc",
            "2026-11-17 edited:a b codescout:abc",
            "2026-11-17 edit:title codescout:abc",
        ] {
            assert_eq!(LogItem::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn an_empty_log_never_disagrees() {
        assert_eq!(log_disagreement("open", &[]), None);
    }

    fn known_log() -> Vec<LogItem> {
        vec![
            item(LogEvent::Created {
                status: "open".into(),
            }),
            item(LogEvent::Changed {
                from: "open".into(),
                to: "known".into(),
            }),
        ]
    }

    #[test]
    fn a_log_that_ends_at_the_status_agrees() {
        assert_eq!(log_disagreement("known", &known_log()), None);
    }

    #[test]
    fn a_hand_edited_status_disagrees() {
        let line = log_disagreement("fixed", &known_log()).expect("disagrees");
        assert_eq!(
            line,
            "the log ends at \"known\" but the status is \"fixed\""
        );
    }

    #[test]
    fn a_confirmation_counts_as_the_last_status() {
        let mut log = known_log();
        log.push(item(LogEvent::Confirmed {
            status: "fixed".into(),
        }));
        assert_eq!(log_disagreement("fixed", &log), None);
        assert_eq!(
            log_disagreement("known", &log).as_deref(),
            Some("the log ends at \"fixed\" but the status is \"known\"")
        );
    }

    #[test]
    fn a_status_with_a_quote_or_newline_stays_on_one_line() {
        let line = log_disagreement("a\"b", &known_log()).expect("disagrees");
        assert!(line.contains("a\\\"b"), "{line}");
        let line = log_disagreement("a\nb", &known_log()).expect("disagrees");
        assert!(!line.contains('\n'), "{line}");
    }
}
