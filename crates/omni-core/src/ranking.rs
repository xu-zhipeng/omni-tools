use crate::{EmptySearchMode, SearchResult};
use chrono::{DateTime, Utc};

/// 得分相同时依次按来源和记录 ID 排序，保持现有结果顺序。
pub fn sort_results(results: &mut [SearchResult]) {
    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.source_order.cmp(&b.source_order))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Compute match score for a result against a query.
/// Uses name, aliases, group, and description to determine relevance.
pub fn score_match(
    query: &str,
    name: &str,
    aliases: &[String],
    group: Option<&str>,
    description: Option<&str>,
) -> f64 {
    if query.is_empty() {
        return 0.0;
    }

    let lowered = query.to_ascii_lowercase();
    let name_lower = name.to_ascii_lowercase();

    // Exact match on name
    if name_lower == lowered {
        return 100.0;
    }

    // Prefix match on name
    if name_lower.starts_with(&lowered) {
        return 70.0;
    }

    // Contains match on name
    if name_lower.contains(&lowered) {
        return 50.0;
    }

    // Check aliases
    for alias in aliases {
        let alias_lower = alias.to_ascii_lowercase();
        if alias_lower == lowered {
            return 60.0;
        }
        if alias_lower.starts_with(&lowered) {
            return 50.0;
        }
        if alias_lower.contains(&lowered) {
            return 40.0;
        }
    }

    // Check group
    if let Some(g) = group {
        let group_lower = g.to_ascii_lowercase();
        if group_lower.contains(&lowered) {
            return 20.0;
        }
    }

    // Check description
    if let Some(d) = description {
        let desc_lower = d.to_ascii_lowercase();
        if desc_lower.contains(&lowered) {
            return 20.0;
        }
    }

    0.0
}

/// Compute final score combining match quality, usage frequency, recency, and manual weight.
pub fn compute_score(
    match_score: f64,
    use_count: u32,
    last_used_at: Option<DateTime<Utc>>,
    sort_weight: i32,
    now: DateTime<Utc>,
    empty_mode: EmptySearchMode,
) -> f64 {
    let mut score = match_score;

    let usage_boost = ((use_count as f64 + 1.0).log10()).min(3.0);
    let recency_boost = if let Some(last_used) = last_used_at {
        let days_since = (now - last_used).num_hours() as f64 / 24.0;
        (1.0 - (days_since / 30.0).min(1.0)) * 5.0
    } else {
        0.5
    };
    let weight_boost = (sort_weight as f64).max(0.0) / 100.0;

    if match_score == 0.0 {
        // Empty query: rank according to user preference
        match empty_mode {
            EmptySearchMode::Recent => {
                score += recency_boost * 2.0;
                score += usage_boost * 2.0;
                score += weight_boost;
                if use_count > 0 {
                    score += 10.0;
                }
            }
            EmptySearchMode::Frequent => {
                score += usage_boost * 5.0;
                score += recency_boost;
                score += weight_boost;
                if use_count > 0 {
                    score += 10.0;
                }
            }
            EmptySearchMode::ConfigOrder => {
                score += weight_boost * 50.0; // sort_weight dominates
                score += usage_boost;
                score += recency_boost * 0.5;
                if use_count > 0 {
                    score += 2.0;
                }
            }
        }
    } else {
        score += usage_boost * 3.0;
        score += recency_boost;
        score += weight_boost;
    }

    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_name_match_gives_highest_score() {
        let score = score_match("hello", "hello", &[], None, None);
        assert_eq!(score, 100.0);
    }

    #[test]
    fn prefix_match_gives_high_score() {
        let score = score_match("hel", "hello", &[], None, None);
        assert_eq!(score, 70.0);
    }

    #[test]
    fn contains_match_gives_medium_score() {
        let score = score_match("ell", "hello", &[], None, None);
        assert_eq!(score, 50.0);
    }

    #[test]
    fn alias_match_works() {
        let score = score_match("gh", "github", &["gh".to_string()], None, None);
        assert_eq!(score, 60.0);
    }

    #[test]
    fn alias_contains_gives_lower_score() {
        let score = score_match("hub", "my app", &["github-hub".to_string()], None, None);
        assert_eq!(score, 40.0);
    }

    #[test]
    fn group_match_gives_low_score() {
        let score = score_match("dev", "hello", &[], Some("dev tools"), None);
        assert_eq!(score, 20.0);
    }

    #[test]
    fn no_match_gives_zero() {
        let score = score_match("xyz", "hello", &[], None, Some("world"));
        assert_eq!(score, 0.0);
    }

    #[test]
    fn case_insensitive_match() {
        let score = score_match("HELLO", "hello", &[], None, None);
        assert_eq!(score, 100.0);
    }

    #[test]
    fn empty_query_no_match_score() {
        let score = score_match("", "hello", &[], None, None);
        assert_eq!(score, 0.0);
    }

    #[test]
    fn compute_score_boosts_usage_and_recency() {
        let now = Utc::now();
        let recent = now - chrono::Duration::hours(1);
        let score = compute_score(50.0, 10, Some(recent), 5, now, EmptySearchMode::Recent);
        assert!(score > 50.0);
    }

    #[test]
    fn empty_query_still_gets_base_score_for_frequent_items() {
        let now = Utc::now();
        let score = compute_score(0.0, 50, Some(now), 0, now, EmptySearchMode::Recent);
        assert!(score > 10.0);
    }
}
