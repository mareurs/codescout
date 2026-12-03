//! `memory` artifact preview: summary and line count.

use crate::librarian::preview::summary;
use serde_json::{json, Value};

pub fn extract(body: &str) -> Value {
    let line_count = if body.is_empty() {
        0
    } else {
        body.lines().count()
    };

    json!({
        "shape": "memory",
        "summary": summary::extract(body),
        "line_count": line_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_falls_back_to_empty_when_body_empty() {
        let v = extract("");
        assert_eq!(v["summary"], "");
    }

    #[test]
    fn summary_uses_body_when_present() {
        let v = extract("# Title\n\nMemory prose here.\n");
        assert_eq!(v["summary"], "Memory prose here.");
    }
}
