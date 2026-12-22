//! What can be changed in Brave, and with which official policies:
//! <https://support.brave.app/hc/en-us/articles/360039248271>. Brave takes
//! Chromium's policies too. Nothing in Brave's own files is changed.

#[cfg(windows)]
pub mod windows;

/// Where Brave reads its policies, under HKEY_LOCAL_MACHINE.
pub const POLICY_KEY: &str = r"SOFTWARE\Policies\BraveSoftware\Brave";

pub struct Extra {
    pub id: &'static str,
    pub name: &'static str,
    /// What the list says while the policies are set, and while they are not.
    pub states: (&'static str, &'static str),
    /// Policy names and their values. Without them, Brave goes back to its
    /// own default.
    pub policies: &'static [(&'static str, u32)],
}

pub const EXTRAS: &[Extra] = &[
    Extra {
        id: "rewards",
        name: "Brave Rewards (crypto for watching ads)",
        states: ("Off", "On"),
        policies: &[("BraveRewardsDisabled", 1)],
    },
    Extra {
        id: "wallet",
        name: "Crypto wallet",
        states: ("Off", "On"),
        policies: &[("BraveWalletDisabled", 1)],
    },
    Extra {
        id: "vpn",
        name: "Paid VPN and its button",
        states: ("Off", "On"),
        policies: &[("BraveVPNDisabled", 1)],
    },
    Extra {
        id: "leo",
        name: "Leo AI chat",
        states: ("Off", "On"),
        policies: &[("BraveAIChatEnabled", 0)],
    },
    Extra {
        id: "news",
        name: "News on the new tab page",
        states: ("Off", "On"),
        policies: &[("BraveNewsDisabled", 1)],
    },
    Extra {
        id: "talk",
        name: "Talk video calls",
        states: ("Off", "On"),
        policies: &[("BraveTalkDisabled", 1)],
    },
    Extra {
        id: "reports",
        name: "Usage reports sent to Brave",
        states: ("Off", "On"),
        policies: &[
            ("BraveP3AEnabled", 0),
            ("BraveStatsPingEnabled", 0),
            ("BraveWebDiscoveryEnabled", 0),
        ],
    },
    Extra {
        id: "memory-saver",
        name: "Memory Saver (unloads tabs you are not using)",
        states: ("On", "Not set"),
        policies: &[("HighEfficiencyModeEnabled", 1)],
    },
    Extra {
        id: "background",
        name: "Running after you close it",
        states: ("Off", "Not set"),
        policies: &[("BackgroundModeEnabled", 0)],
    },
];

/// What Brave has no policy for, so the person does it there: strict
/// blocking, the new tab page, and bringing things over from the old browser.
pub const STEPS: &[&str] = &[
    "1. Strict blocking: brave://settings/shields > Trackers & ads blocking > Aggressive",
    "2. Clean new tab: Customize on a new tab > turn off Show new tab page ads",
    "3. Bookmarks: Brave's menu > Bookmarks > Import Bookmarks and Settings",
    "4. Passwords, in Chrome: chrome://password-manager/settings > Download file",
    "5. Passwords, in Brave: brave://password-manager/settings > import that file",
    "6. Delete the file. Anyone who opens it can read your passwords.",
];

impl Extra {
    /// `read` gives a policy's current value.
    pub fn is_set(&self, read: impl Fn(&str) -> Option<u32>) -> bool {
        self.policies
            .iter()
            .all(|(policy, value)| read(policy) == Some(*value))
    }
}

/// Policies to set, or to give back to Brave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub set: bool,
    ids: Vec<&'static str>,
}

impl Change {
    pub fn new(set: bool, extras: impl IntoIterator<Item = &'static Extra>) -> Self {
        Self {
            set,
            ids: extras.into_iter().map(|extra| extra.id).collect(),
        }
    }

    pub fn extras(&self) -> impl Iterator<Item = &'static Extra> + '_ {
        EXTRAS.iter().filter(|extra| self.ids.contains(&extra.id))
    }

    pub fn args(&self) -> String {
        let word = if self.set { "set" } else { "back" };
        format!("{word} {}", self.ids.join(" "))
    }

    /// Runs as administrator, so it takes known names only.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let (word, ids) = args.split_first().ok_or("nothing to change")?;
        let set = match word.as_str() {
            "set" => true,
            "back" => false,
            _ => return Err(format!("unknown command {word}")),
        };
        if ids.is_empty() {
            return Err("nothing to change".into());
        }
        let extras = ids
            .iter()
            .map(|id| {
                EXTRAS
                    .iter()
                    .find(|extra| extra.id == id)
                    .ok_or_else(|| format!("unknown extra {id}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(set, extras))
    }
}
