//! A page of a file-grouped result: the slice `[offset, offset + limit)` of the order
//! [`cap_grouped`] picks items in.
//!
//! `cap_grouped` keeps the first `budget` items of a round-robin order across files, hottest
//! file first, so a capped result shows breadth, not one file's first hundred hits. That order
//! is deterministic. A page is therefore a slice of it: page 0 is what `cap_grouped` returns,
//! page 1 is the next `limit` items of the same sequence, and the pages partition the result.
//!
//! An item with no `file` key is counted in `total` and never shown, as in `cap_grouped`.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

#[cfg(test)]
use super::file_group::cap_grouped;

/// One page, with the counts that describe the whole result.
pub struct Page {
    /// The items of this page, in their original order.
    pub visible: Vec<Value>,
    /// Every item before paging.
    pub total: usize,
    /// Every distinct file before paging.
    pub files: usize,
    /// Items per file before paging. A file's group on this page shows at most this many.
    pub file_totals: BTreeMap<String, usize>,
}

/// The indexes of `by_file`, in the order `cap_grouped` picks them: files hottest first (ties by
/// path), one item per file per pass, until every file is used up.
fn round_robin_order(by_file: BTreeMap<String, Vec<usize>>) -> Vec<usize> {
    let mut buckets: Vec<(String, Vec<usize>)> = by_file.into_iter().collect();
    buckets.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));

    let mut order: Vec<usize> = Vec::with_capacity(buckets.iter().map(|b| b.1.len()).sum());
    let mut cursors: Vec<usize> = vec![0; buckets.len()];
    loop {
        let mut picked_any = false;
        for (i, (_, indexes)) in buckets.iter().enumerate() {
            if cursors[i] < indexes.len() {
                order.push(indexes[cursors[i]]);
                cursors[i] += 1;
                picked_any = true;
            }
        }
        if !picked_any {
            return order;
        }
    }
}

/// Cut the page `[offset, offset + limit)` out of `items`.
pub fn page_grouped(items: Vec<Value>, offset: usize, limit: usize) -> Page {
    let total = items.len();
    let mut by_file: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, item) in items.iter().enumerate() {
        if let Some(file) = item.get("file").and_then(|v| v.as_str()) {
            by_file.entry(file.to_string()).or_default().push(idx);
        }
    }
    let files = by_file.len();
    let file_totals: BTreeMap<String, usize> = by_file
        .iter()
        .map(|(file, indexes)| (file.clone(), indexes.len()))
        .collect();

    let order = round_robin_order(by_file);
    let start = offset.min(order.len());
    let end = start.saturating_add(limit).min(order.len());
    let picked: HashSet<usize> = order[start..end].iter().copied().collect();
    let visible: Vec<Value> = items
        .into_iter()
        .enumerate()
        .filter_map(|(idx, item)| picked.contains(&idx).then_some(item))
        .collect();

    Page {
        visible,
        total,
        files,
        file_totals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(file: &str, line: usize) -> Value {
        json!({ "file": file, "line": line })
    }

    /// `a` three times, `b` twice, `c` once, in this order. Their original indexes are
    /// a0=0, a1=1, a2=2, b0=3, b1=4, c0=5, and the round-robin order over the files
    /// (hottest first) visits a0, b0, c0, a1, b1, a2.
    fn six() -> Vec<Value> {
        vec![
            item("a.rs", 0),
            item("a.rs", 1),
            item("a.rs", 2),
            item("b.rs", 3),
            item("b.rs", 4),
            item("c.rs", 5),
        ]
    }

    fn lines(page: &Page) -> Vec<u64> {
        page.visible
            .iter()
            .map(|v| v["line"].as_u64().unwrap())
            .collect()
    }

    /// Boundary: page 0 is exactly what `cap_grouped` returns, so a caller that never passes
    /// `offset` sees no change.
    #[test]
    fn page_zero_is_what_cap_grouped_returns() {
        for limit in [1, 2, 3, 5, 6, 100] {
            let (capped, total, files) = cap_grouped(six(), limit);
            let page = page_grouped(six(), 0, limit);
            assert_eq!(page.visible, capped, "limit {limit}");
            assert_eq!(page.total, total, "limit {limit}");
            assert_eq!(page.files, files, "limit {limit}");
        }
    }

    /// Page 1 is the next slice of the round-robin order, shown in original order.
    #[test]
    fn a_page_is_the_next_slice_of_the_round_robin_order() {
        // order: a0 b0 | c0 a1 | b1 a2  ->  originals 0 3 | 5 1 | 4 2, each page sorted.
        assert_eq!(lines(&page_grouped(six(), 0, 2)), vec![0, 3]);
        assert_eq!(lines(&page_grouped(six(), 2, 2)), vec![1, 5]);
        assert_eq!(lines(&page_grouped(six(), 4, 2)), vec![2, 4]);
    }

    /// The pages of one result are disjoint and together hold every item once.
    #[test]
    fn the_pages_partition_the_result() {
        let mut items = Vec::new();
        for (file, n) in [("a.rs", 6), ("b.rs", 3), ("c.rs", 1)] {
            for _ in 0..n {
                items.push(item(file, items.len()));
            }
        }
        let mut seen: Vec<u64> = Vec::new();
        let mut sizes = Vec::new();
        for offset in [0, 4, 8] {
            let page = page_grouped(items.clone(), offset, 4);
            assert_eq!(page.total, 10);
            sizes.push(page.visible.len());
            seen.extend(lines(&page));
        }
        assert_eq!(sizes, vec![4, 4, 2]);
        seen.sort_unstable();
        assert_eq!(seen, (0..10).collect::<Vec<u64>>());
    }

    /// An offset at or past the end leaves no items, and still reports the whole result.
    #[test]
    fn an_offset_past_the_end_is_empty_and_keeps_the_totals() {
        let page = page_grouped(six(), 6, 3);
        assert!(page.visible.is_empty());
        assert_eq!(page.total, 6);
        assert_eq!(page.files, 3);
    }

    /// The per-file totals count every item of the file before paging.
    #[test]
    fn file_totals_count_every_item_before_paging() {
        let page = page_grouped(six(), 2, 2);
        let totals: Vec<(&str, usize)> = page
            .file_totals
            .iter()
            .map(|(f, n)| (f.as_str(), *n))
            .collect();
        assert_eq!(totals, vec![("a.rs", 3), ("b.rs", 2), ("c.rs", 1)]);
    }
}
