//! The default box layout: five boxes, each with the rule that says what belongs in it.

/// The five default boxes, in order: the box key and its filing rule. The rule is one line; a new
/// box of that key gets it as the lead line of its readme.
pub const DEFAULT_BOXES: [(&str, &str); 5] = [
    (
        "codescout",
        "A codescout skill, hook or tool writes it, or it measures codescout tool use.",
    ),
    (
        "quality",
        "A defect or a gap that someone found: something is wrong or missing.",
    ),
    (
        "knowledge",
        "Read to learn what is true or what was decided.",
    ),
    (
        "runtime",
        "Read to decide what to do next; the root ledger lives here.",
    ),
    (
        "knowledge-log",
        "The log of one work stream, kept as history.",
    ),
];

/// The filing rule of `box_key`, when it is one of the [`DEFAULT_BOXES`].
pub fn filing_rule(box_key: &str) -> Option<&'static str> {
    DEFAULT_BOXES
        .iter()
        .find(|(key, _)| *key == box_key)
        .map(|(_, rule)| *rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_five_boxes_have_one_rule_each() {
        assert_eq!(DEFAULT_BOXES.len(), 5);
        let keys: Vec<&str> = DEFAULT_BOXES.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            [
                "codescout",
                "quality",
                "knowledge",
                "runtime",
                "knowledge-log"
            ]
        );
        assert_eq!(
            filing_rule("quality"),
            Some("A defect or a gap that someone found: something is wrong or missing.")
        );
        assert_eq!(
            filing_rule("knowledge-log"),
            Some("The log of one work stream, kept as history.")
        );
        assert_eq!(filing_rule("notes"), None);
    }

    #[test]
    fn every_rule_text_is_pinned() {
        for (key, rule) in [
            (
                "codescout",
                "A codescout skill, hook or tool writes it, or it measures codescout tool use.",
            ),
            (
                "quality",
                "A defect or a gap that someone found: something is wrong or missing.",
            ),
            (
                "knowledge",
                "Read to learn what is true or what was decided.",
            ),
            (
                "runtime",
                "Read to decide what to do next; the root ledger lives here.",
            ),
            (
                "knowledge-log",
                "The log of one work stream, kept as history.",
            ),
        ] {
            assert_eq!(filing_rule(key), Some(rule), "{key}");
        }
    }
}
