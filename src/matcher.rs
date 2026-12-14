use crate::index::AppEntry;

pub fn score(query: &str, name: &str) -> i32 {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return 1;
    }
    let name_lower = name.to_lowercase();
    if name_lower == query {
        return 1000;
    }
    if name_lower.starts_with(&query) {
        return 900 - name_lower.len().min(200) as i32;
    }
    if name_lower.split(|c: char| !c.is_alphanumeric()).any(|word| !word.is_empty() && word.starts_with(&query)) {
        return 850 - name_lower.len().min(200) as i32;
    }
    let initials: String = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .filter_map(|word| word.chars().next())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if initials.starts_with(&query) {
        return 800;
    }
    if let Some(index) = name_lower.find(&query) {
        return 700 - index.min(200) as i32;
    }
    if is_subsequence(&query, &name_lower) {
        return 550 - (name_lower.len().saturating_sub(query.len())).min(200) as i32;
    }
    0
}

fn is_subsequence(query: &str, text: &str) -> bool {
    let mut query_chars = query.chars();
    let mut current = query_chars.next();
    for c in text.chars() {
        if Some(c) == current {
            current = query_chars.next();
            if current.is_none() {
                return true;
            }
        }
    }
    current.is_none()
}

pub fn search(entries: &[AppEntry], query: &str, limit: usize) -> Vec<usize> {
    if query.trim().is_empty() {
        // Prefer real apps (shortcuts / executables) over Start Menu folders when
        // nothing is typed, but keep everything searchable.
        let mut apps: Vec<usize> = (0..entries.len()).filter(|i| !entries[*i].folder).collect();
        apps.sort_by(|a, b| entries[*a].name.to_lowercase().cmp(&entries[*b].name.to_lowercase()));
        let mut folders: Vec<usize> = (0..entries.len()).filter(|i| entries[*i].folder).collect();
        folders.sort_by(|a, b| entries[*a].name.to_lowercase().cmp(&entries[*b].name.to_lowercase()));
        apps.extend(folders);
        apps.truncate(limit);
        return apps;
    }
    let mut scored: Vec<(bool, i32, &str, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let score = score(query, &entry.name);
            (score > 0).then_some((entry.folder, score, entry.name.as_str(), index))
        })
        .collect();
    // Real apps (shortcuts / executables) always come before Start Menu folders,
    // then by match quality and name.
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
    });
    scored.into_iter().take(limit).map(|(_, _, _, index)| index).collect()
}

pub fn best_match(entries: &[AppEntry], query: &str) -> Option<(usize, i32)> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| (index, score(query, &entry.name)))
        .filter(|(_, score)| *score > 0)
        .max_by_key(|(_, score)| *score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranking() {
        assert!(score("calc", "Calculator") > score("calc", "Windows Calculator"));
        assert_eq!(score("paint", "Paint"), 1000);
        assert!(score("vsc", "Visual Studio Code") > 0);
        assert!(score("nop", "Notepad") > 0);
        assert_eq!(score("zzz", "Notepad"), 0);
    }
}
