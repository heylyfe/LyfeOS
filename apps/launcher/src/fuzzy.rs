use crate::Item;

pub fn score_item(item: &Item, query: &str) -> Option<i64> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return Some(0);
    }
    let mut fields = Vec::with_capacity(item.keywords.len() + 1);
    fields.push(item.title.to_lowercase());
    fields.extend(item.keywords.iter().map(|word| word.to_lowercase()));
    terms.into_iter().try_fold(0_i64, |total, term| {
        let best = fields
            .iter()
            .filter_map(|field| score_field(field, &term))
            .max()?;
        Some(total.saturating_add(best))
    })
}

fn score_field(field: &str, term: &str) -> Option<i64> {
    if field == term {
        return Some(1_000);
    }
    if field.starts_with(term) {
        return Some(700_i64.saturating_sub(field.len().saturating_sub(term.len()) as i64));
    }
    if let Some(index) = field.find(term) {
        return Some(500_i64.saturating_sub(index as i64));
    }
    score_subsequence(field, term)
}

fn score_subsequence(field: &str, term: &str) -> Option<i64> {
    let field: Vec<char> = field.chars().collect();
    let mut cursor = 0;
    let mut score = 100_i64;
    let mut previous = None;
    for wanted in term.chars() {
        let mut found = None;
        while cursor < field.len() {
            let index = cursor;
            cursor += 1;
            if field[index] == wanted {
                found = Some(index);
                break;
            }
        }
        let index = found?;
        if let Some(previous) = previous {
            let gap = index.saturating_sub(previous);
            if gap == 1 {
                score = score.saturating_add(12);
            } else {
                score = score.saturating_sub(gap.saturating_sub(1) as i64);
            }
        }
        previous = Some(index);
    }
    Some(score.max(1))
}
