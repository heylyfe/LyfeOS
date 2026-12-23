//! Which graphics card Windows gives a program: the same value that Settings,
//! System, Display, Graphics writes, such as `GpuPreference=2;`.

const NAME: &str = "GpuPreference";

fn parts(value: &str) -> impl Iterator<Item = &str> {
    value.split(';').filter(|part| !part.trim().is_empty())
}

fn is_preference(part: &str) -> bool {
    part.split('=')
        .next()
        .is_some_and(|name| name.trim() == NAME)
}

/// Whether this program always gets the fast card.
pub fn is_fast(value: &str) -> bool {
    parts(value).any(|part| {
        is_preference(part) && part.split('=').nth(1).is_some_and(|how| how.trim() == "2")
    })
}

/// The value with only that changed. `None` when nothing is left in it.
pub fn with_fast(value: &str, fast: bool) -> Option<String> {
    let mut left: Vec<&str> = parts(value).filter(|part| !is_preference(part)).collect();
    if fast {
        left.push("GpuPreference=2");
    }
    (!left.is_empty()).then(|| left.iter().map(|part| format!("{part};")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_choices_in_the_value_stay() {
        assert_eq!(with_fast("", true).as_deref(), Some("GpuPreference=2;"));
        let both = with_fast("AutoHDREnable=2097;GpuPreference=1;", true).unwrap();
        assert_eq!(both, "AutoHDREnable=2097;GpuPreference=2;");
        assert!(is_fast(&both) && !is_fast("GpuPreference=1;") && !is_fast(""));
        let off = with_fast(&both, false);
        assert_eq!(off.as_deref(), Some("AutoHDREnable=2097;"));
        assert_eq!(with_fast("GpuPreference=2;", false), None);
    }
}
