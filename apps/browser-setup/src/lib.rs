//! What can be changed in Brave, and with which official policies:
//! <https://support.brave.app/hc/en-us/articles/360039248271>. Brave takes
//! Chromium's policies too. Nothing in Brave's own files is changed.

#[cfg(windows)]
mod draw;
#[cfg(windows)]
pub mod windows;

/// Where Brave reads its policies, under HKEY_LOCAL_MACHINE.
pub const POLICY_KEY: &str = r"SOFTWARE\Policies\BraveSoftware\Brave";

pub struct Extra {
    pub id: &'static str,
    /// The words next to its switch.
    pub name: &'static str,
    /// Where its switch stands while the policies are set.
    pub on_when_set: bool,
    /// Policy names and their values. Without them, Brave goes back to its
    /// own default.
    pub policies: &'static [(&'static str, u32)],
}

pub const EXTRAS: &[Extra] = &[
    Extra {
        id: "rewards",
        name: "Rewards, crypto for watching ads",
        on_when_set: false,
        policies: &[("BraveRewardsDisabled", 1)],
    },
    Extra {
        id: "wallet",
        name: "Crypto wallet",
        on_when_set: false,
        policies: &[("BraveWalletDisabled", 1)],
    },
    Extra {
        id: "vpn",
        name: "Paid VPN and its button",
        on_when_set: false,
        policies: &[("BraveVPNDisabled", 1)],
    },
    Extra {
        id: "leo",
        name: "Leo AI chat",
        on_when_set: false,
        policies: &[("BraveAIChatEnabled", 0)],
    },
    Extra {
        id: "news",
        name: "News on the new tab page",
        on_when_set: false,
        policies: &[("BraveNewsDisabled", 1)],
    },
    Extra {
        id: "talk",
        name: "Talk video calls",
        on_when_set: false,
        policies: &[("BraveTalkDisabled", 1)],
    },
    Extra {
        id: "reports",
        name: "Usage reports sent to Brave",
        on_when_set: false,
        policies: &[
            ("BraveP3AEnabled", 0),
            ("BraveStatsPingEnabled", 0),
            ("BraveWebDiscoveryEnabled", 0),
        ],
    },
    Extra {
        id: "memory-saver",
        name: "Unload tabs you are not using",
        on_when_set: true,
        policies: &[("HighEfficiencyModeEnabled", 1)],
    },
    Extra {
        id: "background",
        name: "Stop Brave when you close it",
        on_when_set: true,
        policies: &[("BackgroundModeEnabled", 0)],
    },
];

/// What Brave has no policy for, so the person does it there: strict
/// blocking, the new tab page, and bringing things over from the old browser.
pub const STEPS: &[(&str, &str)] = &[
    (
        "Block more ads",
        "Open brave://settings/shields and set Trackers & ads blocking to Aggressive",
    ),
    (
        "Clear the new tab page",
        "Choose Customize on a new tab and turn off Show new tab page ads",
    ),
    (
        "Bring your bookmarks",
        "In Brave's menu, choose Bookmarks, then Import Bookmarks and Settings",
    ),
    (
        "Save your passwords from Chrome",
        "Open chrome://password-manager/settings and choose Download file",
    ),
    (
        "Give them to Brave",
        "Open brave://password-manager/settings and import that file",
    ),
    (
        "Delete the file",
        "Anyone who opens it can read your passwords",
    ),
];

impl Extra {
    /// `read` gives a policy's current value.
    pub fn is_set(&self, read: impl Fn(&str) -> Option<u32>) -> bool {
        self.policies
            .iter()
            .all(|(policy, value)| read(policy) == Some(*value))
    }
}

/// Extras whose policies to set (`true`) or give back to Brave (`false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change(Vec<(usize, bool)>);

impl Change {
    /// Places in [`EXTRAS`].
    pub fn new(extras: impl IntoIterator<Item = (usize, bool)>) -> Self {
        Self(extras.into_iter().collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn extras(&self) -> impl Iterator<Item = (&'static Extra, bool)> + '_ {
        self.0.iter().map(|(index, set)| (&EXTRAS[*index], *set))
    }

    /// Such as `+vpn -leo`.
    pub fn args(&self) -> String {
        let words: Vec<_> = self
            .extras()
            .map(|(extra, set)| format!("{}{}", if set { '+' } else { '-' }, extra.id))
            .collect();
        words.join(" ")
    }

    /// Runs as administrator, so it takes known names only.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        if args.is_empty() {
            return Err("nothing to change".into());
        }
        args.iter()
            .map(|word| {
                let (set, id) = match (word.strip_prefix('+'), word.strip_prefix('-')) {
                    (Some(id), _) => (true, id),
                    (_, Some(id)) => (false, id),
                    _ => return Err(format!("unknown command {word}")),
                };
                let index = EXTRAS.iter().position(|extra| extra.id == id);
                Ok((index.ok_or_else(|| format!("unknown extra {id}"))?, set))
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
}
