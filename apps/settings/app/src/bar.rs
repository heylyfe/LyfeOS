//! The switch for the floating bar. The bar is a part of Widgets, which this
//! asks to show or hide it.

/// Below `%LOCALAPPDATA%`, where Setup puts it.
pub const WIDGETS: &str = r"Programs\LyfeOS\widgets\launch.exe";
/// Below `%APPDATA%`.
pub const FILE: &str = r"LyfeOS\Widgets\bar.json";
/// The hidden window that is there while Widgets runs.
pub const WINDOW: &str = "LyfeOS.Widgets.Host";

pub fn word(on: bool) -> &'static str {
    if on {
        "bar-on"
    } else {
        "bar-off"
    }
}

/// What Widgets wrote down.
pub fn is_on(file: &str) -> bool {
    let saved: serde_json::Value = serde_json::from_str(file).unwrap_or_default();
    saved["on"] == true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_understands_the_switch() {
        let widgets = include_str!("../../../widgets/src/windows.rs");
        for text in [WINDOW, word(true), word(false)] {
            assert!(widgets.contains(&format!("\"{text}\"")), "{text}");
        }
        let strip = include_str!("../../../widgets/src/strip.rs");
        assert!(strip.contains(&format!("r\"{FILE}\"")));
    }

    #[test]
    fn a_missing_or_broken_file_is_off() {
        assert!(is_on(r#"{"on": true, "places": []}"#));
        for text in [r#"{"on": false}"#, "", "{", "[]"] {
            assert!(!is_on(text), "{text}");
        }
    }
}
