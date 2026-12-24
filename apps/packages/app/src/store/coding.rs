//! The tools for "Set up coding": which there are, which are ticked, and what
//! WinGet is asked to do about them.

use std::collections::HashSet;

/// An app of WinGet's list, under the name that people know.
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
}

const fn tool(id: &'static str, name: &'static str) -> Tool {
    Tool { id, name }
}

/// Microsoft's compiler. Rust cannot build a program for Windows without it.
const BUILD_TOOLS: &str = "Microsoft.VisualStudio.BuildTools";
const RUST: &str = "Rustlang.Rustup";
/// Without this only an empty installer arrives. The words are Microsoft's.
const CPP: &str =
    "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended";

/// Installed from the first to the last, so what another tool needs is above it.
pub const SHELVES: &[(&str, &[Tool])] = &[
    (
        "Start here",
        &[
            tool("Git.Git", "Git"),
            tool("Microsoft.VisualStudioCode", "Visual Studio Code"),
            tool("GitHub.GitHubDesktop", "GitHub Desktop"),
        ],
    ),
    (
        "Languages",
        &[
            tool("OpenJS.NodeJS.LTS", "Node.js"),
            tool(BUILD_TOOLS, "C++ Build Tools"),
            tool(RUST, "Rust"),
            tool("Microsoft.DotNet.SDK.10", ".NET 10"),
            tool("GoLang.Go", "Go"),
            tool("EclipseAdoptium.Temurin.25.JDK", "Java 25"),
        ],
    ),
    (
        "AI that codes with you",
        &[
            tool("Anthropic.ClaudeCode", "Claude Code"),
            tool("OpenAI.Codex", "Codex"),
            tool("MistralAI.MistralVibe", "Mistral Vibe"),
        ],
    ),
    (
        "Games and phones",
        &[
            tool("GodotEngine.GodotEngine", "Godot"),
            tool("Unity.UnityHub", "Unity Hub"),
            tool("Google.AndroidStudio", "Android Studio"),
        ],
    ),
    (
        "Other editors",
        &[
            tool("ZedIndustries.Zed", "Zed"),
            tool("Notepad++.Notepad++", "Notepad++"),
            tool("Anysphere.Cursor", "Cursor"),
        ],
    ),
    (
        "For later",
        &[
            tool("GitHub.cli", "GitHub CLI"),
            tool("Docker.DockerDesktop", "Docker Desktop"),
            tool("DBBrowserForSQLite.DBBrowserForSQLite", "DB Browser"),
        ],
    ),
];

/// Ticked before anyone touches anything.
const USUAL: [&str; 3] = ["Git.Git", "Microsoft.VisualStudioCode", "OpenJS.NodeJS.LTS"];

/// More than 500 MB each.
const LARGE: [&str; 3] = [BUILD_TOOLS, "Google.AndroidStudio", "Docker.DockerDesktop"];

/// On the large panel that leads here.
pub const FACES: [&str; 6] = [
    "Git.Git",
    "Microsoft.VisualStudioCode",
    "OpenJS.NodeJS.LTS",
    RUST,
    "Anthropic.ClaudeCode",
    "GodotEngine.GodotEngine",
];

pub fn all() -> impl Iterator<Item = &'static Tool> {
    SHELVES.iter().flat_map(|(_, tools)| *tools)
}

pub fn find(id: &str) -> Option<&'static Tool> {
    all().find(|tool| tool.id.eq_ignore_ascii_case(id))
}

pub fn usual() -> HashSet<&'static str> {
    USUAL.into()
}

/// Ticks a tool or takes its tick away. Rust brings what it cannot do without.
pub fn toggle(ticked: &mut HashSet<&'static str>, id: &'static str) {
    if !ticked.remove(id) {
        ticked.insert(id);
        if id == RUST {
            ticked.insert(BUILD_TOOLS);
        }
    }
}

/// `Git, Rust and Go`.
pub fn names(tools: &[&Tool]) -> String {
    match tools {
        [] => String::new(),
        [one] => one.name.into(),
        [most @ .., last] => {
            let most: Vec<&str> = most.iter().map(|tool| tool.name).collect();
            format!("{} and {}", most.join(", "), last.name)
        }
    }
}

/// What has to be agreed to before anything is installed.
pub fn question(tools: &[&Tool]) -> String {
    let mut words = format!("Install {}?\n\n", names(tools));
    let large: Vec<&Tool> = tools
        .iter()
        .filter(|tool| LARGE.contains(&tool.id))
        .copied()
        .collect();
    if !large.is_empty() {
        words += &format!("Large downloads: {}.\n\n", names(&large));
    }
    words
        + "WinGet gets them one after another in its own window, and asks about licence terms \
             there. Windows asks before an installer changes the whole PC."
}

/// The arguments for cmd.exe: one window that installs one tool after another
/// and stays open at the end. `winget import` would need only one call, but the
/// WinGet that people have cannot tell an installer which parts to add there.
pub fn command_line(tools: &[&Tool]) -> String {
    let mut line = String::from("/d /s /c \"");
    for tool in tools {
        line += &format!(
            "winget install --id {} --exact --source winget --no-upgrade",
            tool.id
        );
        if tool.id == BUILD_TOOLS {
            line += &format!(" --override \"{CPP}\"");
        }
        // Goes on when one of them fails.
        line += " & ";
    }
    line + "pause\""
}

#[cfg(test)]
mod tests {
    use super::super::shelves::words;
    use super::*;

    #[test]
    fn every_tool_is_known_once_and_says_what_it_is_for() {
        let ids: HashSet<&str> = all().map(|tool| tool.id).collect();
        assert_eq!(ids.len(), all().count());
        assert!(ids.iter().all(|id| words(id).is_some()), "{ids:?}");
        let named = USUAL.iter().chain(&LARGE).chain(&FACES);
        assert!(named.into_iter().all(|id| ids.contains(id)));
    }

    #[test]
    fn rust_brings_the_compiler_and_installs_after_it() {
        let mut ticked = HashSet::new();
        toggle(&mut ticked, RUST);
        assert_eq!(ticked, [RUST, BUILD_TOOLS].into());
        let order: Vec<&str> = all().map(|tool| tool.id).collect();
        let place = |id| order.iter().position(|one| *one == id);
        assert!(place(BUILD_TOOLS) < place(RUST));
        // It may be on this PC in another form.
        toggle(&mut ticked, BUILD_TOOLS);
        assert_eq!(ticked, [RUST].into());
    }

    #[test]
    fn one_window_installs_everything_and_nothing_is_accepted_ahead() {
        let tools: Vec<&Tool> = [BUILD_TOOLS, RUST]
            .iter()
            .filter_map(|id| find(id))
            .collect();
        let line = command_line(&tools);
        assert_eq!(
            line,
            "/d /s /c \"winget install --id Microsoft.VisualStudio.BuildTools --exact --source \
             winget --no-upgrade --override \"--wait --passive --add \
             Microsoft.VisualStudio.Workload.VCTools --includeRecommended\" & winget install --id \
             Rustlang.Rustup --exact --source winget --no-upgrade & pause\""
        );
        assert!(!command_line(&all().collect::<Vec<_>>()).contains("accept"));
        // cmd.exe takes no more than this.
        assert!(command_line(&all().collect::<Vec<_>>()).len() < 8000);
        // Nothing in a name can end one command and start another.
        let plain = |c: char| c.is_ascii_alphanumeric() || ".+-".contains(c);
        assert!(all().all(|tool| tool.id.chars().all(plain)));
        assert!(question(&tools)
            .starts_with("Install C++ Build Tools and Rust?\n\nLarge downloads: C++ Build Tools."));
    }
}
