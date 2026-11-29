//! Session liveness: whether a session is running, as the session registry tells it.
//!
//! The flush, the pending view and the record step ask it; a change here changes all of them.

use std::path::PathBuf;

use super::Session;
use crate::librarian::session_registry::{
    default_profile_dirs, ClaimLiveness, RealProcProbe, SessionRegistry,
};

/// Whether a session is running, as the session registry tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Liveness {
    Live {
        pid: i64,
    },
    Dead,
    /// The registries searched here do not know the session.
    Unknown,
}

/// The [`Liveness`] of a registry answer: `UnresolvableHere` is `Unknown`.
pub fn liveness_of(claim: &ClaimLiveness) -> Liveness {
    match claim {
        ClaimLiveness::Live { pid, .. } => Liveness::Live { pid: *pid },
        ClaimLiveness::Dead { .. } => Liveness::Dead,
        ClaimLiveness::UnresolvableHere { .. } => Liveness::Unknown,
    }
}

/// The liveness of a session id, as the registry of the `.claude*/sessions` folders under `home`
/// tells it (`None`: no registry, every session is unknown). The registry is read on the first
/// question, so a caller that never asks never reads it.
pub(super) fn liveness_from(home: Option<PathBuf>) -> Box<dyn Fn(&str) -> Liveness> {
    let registry: std::cell::OnceCell<Option<SessionRegistry>> = std::cell::OnceCell::new();
    Box::new(move |sid: &str| {
        if Session::codex_root(sid).is_some() {
            return Liveness::Unknown;
        }
        let loaded = registry.get_or_init(|| {
            home.as_ref()
                .map(|home| SessionRegistry::load(&default_profile_dirs(home)))
        });
        match loaded {
            Some(r) => liveness_of(&r.resolve(sid, &RealProcProbe)),
            None => Liveness::Unknown,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // mutation: map `UnresolvableHere` to `Live` or `Dead`.
    #[test]
    fn liveness_of_maps_the_registry_answer() {
        use crate::librarian::session_registry::SessionRegistry;
        struct NoProc;
        impl crate::librarian::session_registry::ProcProbe for NoProc {
            fn starttime(&self, _: i64) -> Option<String> {
                None
            }
            fn socket_exists(&self, _: &str) -> bool {
                false
            }
        }
        let empty = SessionRegistry::load(&[]);
        assert_eq!(
            liveness_of(&empty.resolve("nobody", &NoProc)),
            Liveness::Unknown
        );
        let live = ClaimLiveness::Live {
            pid: 42,
            name: None,
            cwd: None,
            address: String::new(),
        };
        assert_eq!(liveness_of(&live), Liveness::Live { pid: 42 });
        let dead = ClaimLiveness::Dead {
            pid: 42,
            name: None,
            reason: crate::librarian::session_registry::DeadReason::ProcessGone,
        };
        assert_eq!(liveness_of(&dead), Liveness::Dead);
    }
}
