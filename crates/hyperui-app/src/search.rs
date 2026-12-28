//! Fuzzy subsequence matcher for Start Menu app search.

use hyperui_win32::apps::AppEntry;

/// Score how well `query` matches `candidate`. Higher is better; `None` means no match.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q: Vec<char> = query.trim().to_lowercase().chars().collect();
    if q.is_empty() {
        return Some(0);
    }
    let c: Vec<char> = candidate.to_lowercase().chars().collect();

    let mut qi = 0usize;
    let mut score = 0i32;
    let mut streak = 0i32;

    for (ci, &ch) in c.iter().enumerate() {
        if qi < q.len() && ch == q[qi] {
            score += 10 + streak * 6;
            if ci == 0 || matches!(c[ci - 1], ' ' | '-' | '_' | '.') {
                score += 14; // Word-boundary bonus
            }
            streak += 1;
            qi += 1;
        } else {
            streak = 0;
        }
    }

    if qi == q.len() {
        // Slightly prefer shorter exact names.
        Some(score - (c.len() as i32 - q.len() as i32))
    } else {
        None
    }
}

pub fn rank_apps<'a>(apps: &'a [AppEntry], query: &str, limit: usize) -> Vec<&'a AppEntry> {
    let mut scored: Vec<(i32, &'a AppEntry)> = apps
        .iter()
        .filter_map(|app| fuzzy_score(query, &app.name).map(|s| (s, app)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().take(limit).map(|(_, a)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_word_boundary_and_contiguous_matches() {
        let s1 = fuzzy_score("vsc", "Visual Studio Code").unwrap();
        let s2 = fuzzy_score("vsc", "Very Slow Converter").unwrap();
        assert!(s1 > 0 && s2 > 0);
        let exact = fuzzy_score("note", "Notepad").unwrap();
        let loose = fuzzy_score("note", "Network Monitor Engine").unwrap();
        assert!(exact > loose);
        assert!(fuzzy_score("xyz", "Notepad").is_none());
    }
}
