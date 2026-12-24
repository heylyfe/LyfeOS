//! Calendar from the taskbar clock. Windows has no supported way to do this, so
//! it needs Windhawk, which loads an add-on into the running taskbar. Marie
//! asked for this one exception to "no injection" on 2026-12-24. It is off
//! until the person accepts the risks, and nothing installs it by itself.

/// Only this user's. The add-on reads it at each click, so off is off at once.
pub const FOLDER: &str = r"Software\LyfeOS\Calendar";
pub const SWITCH: &str = "OpenFromClock";
/// Below `%LOCALAPPDATA%`, where Setup puts it.
pub const CALENDAR: &str = r"Programs\LyfeOS\calendar\launch.exe";

/// The add-on as text. Windhawk builds it on this PC.
pub const ADD_ON: &str = include_str!("../../../calendar/windhawk/taskbar-clock-calendar.wh.cpp");

pub const WINDHAWK: &str = "RamenSoftware.Windhawk";

const RISKS: &str =
    "1. A Windows update can break the taskbar, until you turn this off or Windhawk is updated.

2. A game's anti-cheat may take Windhawk for a cheat. Your game account could be banned for good.";

/// Asked before the switch goes on. One box, also when Windhawk is missing.
pub fn question(windhawk_is_here: bool) -> String {
    let (first, last) = if windhawk_is_here {
        (
            "This uses Windhawk to change the running Windows taskbar.",
            "Do you accept both risks and turn it on?",
        )
    } else {
        (
            "This needs Windhawk. Download it?\n\nWindhawk is a free program that is not made by LyfeOS. It changes the running Windows taskbar. Close your games first.",
            "Do you accept both risks and download it?",
        )
    };
    format!("{first}\n\n{RISKS}\n\n{last}")
}

/// The words on the buttons are those of Windhawk 1.7.3.
pub const ONLY_EXPLORER: &str = "Do this before you start a game. Windhawk then loads into Explorer, which draws the taskbar, and into nothing else.

In Windhawk:

1. Open Settings, Advanced settings, More advanced settings.
2. In \"Process exclusion list\", type  *
3. In \"Process inclusion list\", type  explorer.exe
4. Press \"Save and restart Windhawk\".

An anti-cheat can still see that Windhawk is running. To be safer, press Exit on its icon beside the clock before you play.";

pub const PASTE: &str = "The add-on is copied.

In Windhawk:

1. Press \"Create a New Mod\".
2. Click in the text, then press Ctrl+A and Ctrl+V.
3. Press \"Compile Mod\" and wait until it is done.
4. Press \"Exit Editing Mode\".

Then click the clock. If Windows' own calendar still opens, sign out and in once.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_add_on_reads_what_settings_writes_and_enters_explorer_only() {
        let twice = |text: &str| text.replace('\\', r"\\");
        for text in [&twice(FOLDER), SWITCH, &twice(CALENDAR)] {
            assert!(ADD_ON.contains(&format!("{text}\"")), "{text}");
        }
        let into: Vec<_> = ADD_ON
            .lines()
            .filter_map(|line| line.strip_prefix("// @include"))
            .map(str::trim)
            .collect();
        assert_eq!(into, ["explorer.exe"]);
    }

    #[test]
    fn the_question_names_both_risks() {
        for here in [true, false] {
            let question = question(here);
            assert!(question.contains("break the taskbar"));
            assert!(question.contains("banned for good"));
            assert_eq!(question.contains("Download it?"), !here);
        }
    }
}
