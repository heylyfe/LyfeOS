pub const MAX_QUERY_CHARS: usize = 128;

pub fn matches_query(query: &str, fields: &[&str]) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        return false;
    }
    let query = query.to_lowercase();
    query.split_whitespace().all(|term| {
        fields
            .iter()
            .any(|field| field.to_lowercase().contains(term))
    })
}
