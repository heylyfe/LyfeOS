//! Which Brave extras can be switched off, and with which of Brave's own
//! policies: <https://support.brave.app/hc/en-us/articles/360039248271>.
//! Nothing in Brave's own files is changed.

#[cfg(windows)]
pub mod windows;

/// Where Brave reads its policies, under HKEY_LOCAL_MACHINE.
pub const POLICY_KEY: &str = r"SOFTWARE\Policies\BraveSoftware\Brave";

pub struct Extra {
    pub id: &'static str,
    pub name: &'static str,
    /// Policy names with the value that switches this extra off. Without the
    /// value, Brave goes back to its own default.
    pub off: &'static [(&'static str, u32)],
}

pub const EXTRAS: &[Extra] = &[
    Extra {
        id: "rewards",
        name: "Brave Rewards (crypto for watching ads)",
        off: &[("BraveRewardsDisabled", 1)],
    },
    Extra {
        id: "wallet",
        name: "Crypto wallet",
        off: &[("BraveWalletDisabled", 1)],
    },
    Extra {
        id: "vpn",
        name: "Paid VPN and its button",
        off: &[("BraveVPNDisabled", 1)],
    },
    Extra {
        id: "leo",
        name: "Leo AI chat",
        off: &[("BraveAIChatEnabled", 0)],
    },
    Extra {
        id: "news",
        name: "News on the new tab page",
        off: &[("BraveNewsDisabled", 1)],
    },
    Extra {
        id: "talk",
        name: "Talk video calls",
        off: &[("BraveTalkDisabled", 1)],
    },
    Extra {
        id: "reports",
        name: "Usage reports sent to Brave",
        off: &[
            ("BraveP3AEnabled", 0),
            ("BraveStatsPingEnabled", 0),
            ("BraveWebDiscoveryEnabled", 0),
        ],
    },
];

/// Shown while the person brings their things over from their old browser.
pub const IMPORT_STEPS: &[&str] = &[
    "1. In Brave: menu > Bookmarks > Import Bookmarks and Settings",
    "2. In Chrome: chrome://password-manager/settings > Download file",
    "3. In Brave: brave://password-manager/settings > import that file",
    "4. Delete the file. Anyone who opens it can read your passwords.",
];

impl Extra {
    /// `read` gives a policy's current value.
    pub fn is_off(&self, read: impl Fn(&str) -> Option<u32>) -> bool {
        self.off
            .iter()
            .all(|(policy, off)| read(policy) == Some(*off))
    }
}

/// Extras to switch off, or to give back to Brave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub off: bool,
    ids: Vec<&'static str>,
}

impl Change {
    pub fn new(off: bool, extras: impl IntoIterator<Item = &'static Extra>) -> Self {
        Self {
            off,
            ids: extras.into_iter().map(|extra| extra.id).collect(),
        }
    }

    pub fn extras(&self) -> impl Iterator<Item = &'static Extra> + '_ {
        EXTRAS.iter().filter(|extra| self.ids.contains(&extra.id))
    }

    pub fn args(&self) -> String {
        let word = if self.off { "off" } else { "back" };
        format!("{word} {}", self.ids.join(" "))
    }

    /// Runs as administrator, so it takes known names only.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let (word, ids) = args.split_first().ok_or("nothing to change")?;
        let off = match word.as_str() {
            "off" => true,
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
        Ok(Self::new(off, extras))
    }
}
