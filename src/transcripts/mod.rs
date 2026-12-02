//! Typed text of harness session transcripts.

pub mod claude_code;
pub mod layout;
pub mod search;
pub mod sync;

/// Who typed a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    Operator,
    Agent,
}

impl Speaker {
    pub fn as_str(&self) -> &'static str {
        match self {
            Speaker::Operator => "operator",
            Speaker::Agent => "agent",
        }
    }
}

/// One typed turn of a transcript, with noise already stripped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub uuid: String,
    /// The record's timestamp string, unchanged.
    pub timestamp: String,
    pub speaker: Speaker,
    pub cwd: String,
    pub git_branch: String,
    pub text: String,
}
