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
    /// Topo distance from HEAD to the latest reviewed event's head_commit.
    /// None = unknown (commits not indexed yet); treated as "within horizon".
    pub topo_distance_from_head: Option<i64>,
    /// Configured horizon (commits).
    pub freshness_horizon: i64,
}

/// Default freshness horizon (commit distance). Sites that don't yet derive
/// topological distance pass `None` for `topo_distance_from_head`, so this
/// constant is effectively unused in v1 — it is plumbed for v1.1.
pub const FRESHNESS_HORIZON_DEFAULT: i64 = 50;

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
    if let Some(d) = input.topo_distance_from_head {
        if d > input.freshness_horizon {
            return Freshness::Stale;
        }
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
            topo_distance_from_head: Some(0),
            freshness_horizon: 50,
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
    fn stale_beyond_horizon() {
        let mut i = base();
        i.topo_distance_from_head = Some(100);
        assert_eq!(compute(i), Freshness::Stale);
    }

    #[test]
    fn fresh_within_horizon() {
        assert_eq!(compute(base()), Freshness::Fresh);
    }
}
