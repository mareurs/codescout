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
    /// File mtime in ms epoch.
    pub file_updated_at: i64,
}

pub fn compute(input: FreshnessInputs) -> Freshness {
    if input.superseded {
        return Freshness::Superseded;
    }
    let Some(reviewed_at) = input.latest_reviewed_at else {
        return Freshness::Unknown;
    };
    if input.file_updated_at > reviewed_at {
        return Freshness::Stale;
    }
    Freshness::Fresh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> FreshnessInputs {
        FreshnessInputs {
            superseded: false,
            latest_reviewed_at: Some(100),
            file_updated_at: 50,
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
}
