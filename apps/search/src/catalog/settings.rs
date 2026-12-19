//! Curated Windows settings and tools.
//!
//! Static, auditable data: no registry crawling and no shell enumeration. Each
//! entry opens a documented `ms-settings:` URI or a standard Windows tool.
//! Aliases are explicit so "wifi", "dark mode" or "mic" find the right page.

use std::path::PathBuf;

use crate::model::{Action, SearchItem, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// `ms-settings:` and similar protocol URIs.
    Uri(&'static str),
    /// A standard Windows tool resolved by the shell.
    Shell(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct SettingDef {
    pub title: &'static str,
    pub category: &'static str,
    pub target: Target,
    pub keywords: &'static [&'static str],
}

macro_rules! uri {
    ($title:literal, $category:literal, $uri:literal $(, $kw:literal)*) => {
        SettingDef { title: $title, category: $category, target: Target::Uri($uri), keywords: &[$($kw),*] }
    };
}
macro_rules! tool {
    ($title:literal, $category:literal, $cmd:literal $(, $kw:literal)*) => {
        SettingDef { title: $title, category: $category, target: Target::Shell($cmd), keywords: &[$($kw),*] }
    };
}

pub const SETTINGS: &[SettingDef] = &[
    // Display
    uri!("Display", "Display", "ms-settings:display", "screen", "monitor", "brightness", "resolution"),
    uri!("Night light", "Display", "ms-settings:nightlight", "blue light", "warm", "color"),
    uri!("Advanced display", "Display", "ms-settings:display-advanced", "refresh rate", "hdr", "monitor"),
    uri!("Graphics settings", "Display", "ms-settings:display-advancedgraphics", "gpu", "graphics", "performance"),
    uri!("Project display", "Display", "ms-settings:project", "second screen", "duplicate", "extend"),
    // Sound
    uri!("Sound", "Sound", "ms-settings:sound", "audio", "speaker", "volume"),
    uri!("Sound devices", "Sound", "ms-settings:sound-devices", "audio", "output", "input", "speaker"),
    uri!("App volume", "Sound", "ms-settings:apps-volume", "mixer", "volume", "audio"),
    tool!("Sound control panel", "Sound", "mmsys.cpl", "audio", "playback", "recording", "mixer"),
    // Network
    uri!("Network", "Network", "ms-settings:network", "internet", "connection"),
    uri!("Network status", "Network", "ms-settings:network-status", "internet", "connection", "adapter"),
    uri!("Wi-Fi", "Network", "ms-settings:network-wifi", "wifi", "wireless", "network"),
    uri!("Ethernet", "Network", "ms-settings:network-ethernet", "lan", "cable", "network"),
    uri!("VPN", "Network", "ms-settings:network-vpn", "tunnel", "network"),
    uri!("Proxy", "Network", "ms-settings:network-proxy", "http proxy", "network"),
    uri!("Mobile hotspot", "Network", "ms-settings:network-mobilehotspot", "tethering", "wifi", "share"),
    uri!("Airplane mode", "Network", "ms-settings:network-airplanemode", "flight", "wireless", "radio"),
    uri!("Cellular", "Network", "ms-settings:network-cellular", "mobile", "sim", "modem"),
    uri!("Dial-up", "Network", "ms-settings:network-dialup", "modem", "pppoe"),
    uri!("Advanced network settings", "Network", "ms-settings:network-advancedsettings", "adapter", "dns", "ip"),
    // Personalization
    uri!("Personalization", "Personalization", "ms-settings:personalization", "theme", "appearance"),
    uri!("Background", "Personalization", "ms-settings:personalization-background", "wallpaper", "desktop"),
    uri!("Colors", "Personalization", "ms-settings:personalization-colors", "dark mode", "light mode", "accent", "theme"),
    uri!("Themes", "Personalization", "ms-settings:themes", "appearance", "dark mode"),
    uri!("Lock screen", "Personalization", "ms-settings:lockscreen", "login", "wallpaper"),
    uri!("Start settings", "Personalization", "ms-settings:personalization-start", "menu", "tiles", "layout"),
    uri!("Taskbar", "Personalization", "ms-settings:taskbar", "dock", "tray", "system icons"),
    uri!("Fonts", "Personalization", "ms-settings:fonts", "typeface", "install font"),
    uri!("Text input", "Personalization", "ms-settings:personalization-textinput", "keyboard", "cursor", "caret"),
    // Apps
    uri!("Installed apps", "Apps", "ms-settings:installed-apps", "programs", "software", "remove"),
    uri!("Apps & features", "Apps", "ms-settings:appsfeatures", "programs", "software", "uninstall"),
    uri!("Default apps", "Apps", "ms-settings:defaultapps", "associations", "file type", "browser"),
    uri!("Startup apps", "Apps", "ms-settings:startupapps", "autostart", "boot", "login"),
    uri!("Optional features", "Apps", "ms-settings:optionalfeatures", "windows features", "capabilities", "install"),
    uri!("Apps for websites", "Apps", "ms-settings:appsforwebsites", "protocol", "links"),
    tool!("Programs and Features", "Apps", "appwiz.cpl", "uninstall", "software", "programs"),
    // Accounts
    uri!("Accounts", "Accounts", "ms-settings:accounts", "profile", "sign in"),
    uri!("Your info", "Accounts", "ms-settings:yourinfo", "profile", "account", "avatar"),
    uri!("Email & accounts", "Accounts", "ms-settings:emailandaccounts", "work", "school", "microsoft"),
    uri!("Sign-in options", "Accounts", "ms-settings:signinoptions", "password", "pin", "hello", "security"),
    uri!("Other users", "Accounts", "ms-settings:otherusers", "family", "accounts", "add user"),
    uri!("Access work or school", "Accounts", "ms-settings:workplace", "organization", "domain"),
    // Time & language
    uri!("Date & time", "Time & language", "ms-settings:dateandtime", "clock", "timezone", "calendar"),
    uri!("Language & region", "Time & language", "ms-settings:language", "locale", "keyboard", "language pack"),
    uri!("Region", "Time & language", "ms-settings:region", "country", "locale", "format"),
    uri!("Speech", "Time & language", "ms-settings:speech", "voice", "language", "microphone"),
    uri!("Keyboard", "Time & language", "ms-settings:keyboard", "layout", "input", "language"),
    tool!("Region control panel", "Time & language", "intl.cpl", "locale", "format", "country"),
    tool!("Date and time control panel", "Time & language", "timedate.cpl", "clock", "timezone", "calendar"),
    // Gaming
    uri!("Game Bar", "Gaming", "ms-settings:gaming-gamebar", "overlay", "capture", "xbox"),
    uri!("Game Mode", "Gaming", "ms-settings:gaming-gamemode", "performance", "games"),
    uri!("Captures", "Gaming", "ms-settings:gaming-captures", "screenshot", "recording", "video"),
    uri!("Xbox networking", "Gaming", "ms-settings:gaming-xboxnetworking", "nat", "multiplayer", "xbox"),
    // Accessibility
    uri!("Accessibility", "Accessibility", "ms-settings:easeofaccess", "ease of access", "a11y"),
    uri!("Visual effects", "Accessibility", "ms-settings:easeofaccess-visualeffects", "animation", "transparency", "reduced motion"),
    uri!("Narrator", "Accessibility", "ms-settings:easeofaccess-narrator", "screen reader", "speech"),
    uri!("Magnifier", "Accessibility", "ms-settings:easeofaccess-magnifier", "zoom", "screen"),
    uri!("Color filters", "Accessibility", "ms-settings:easeofaccess-colorfilter", "colorblind", "contrast"),
    uri!("Contrast themes", "Accessibility", "ms-settings:easeofaccess-highcontrast", "high contrast", "theme"),
    uri!("Keyboard accessibility", "Accessibility", "ms-settings:easeofaccess-keyboard", "sticky keys", "filter keys"),
    uri!("Mouse accessibility", "Accessibility", "ms-settings:easeofaccess-mouse", "pointer", "cursor"),
    uri!("Hearing accessibility", "Accessibility", "ms-settings:easeofaccess-hearing", "captions", "audio"),
    uri!("Speech recognition", "Accessibility", "ms-settings:easeofaccess-speechrecognition", "voice", "dictation"),
    uri!("Text cursor", "Accessibility", "ms-settings:easeofaccess-textcursor", "caret", "cursor", "thickness"),
    // Privacy
    uri!("Privacy", "Privacy", "ms-settings:privacy", "permissions", "data"),
    uri!("Location privacy", "Privacy", "ms-settings:privacy-location", "gps", "permission"),
    uri!("Camera privacy", "Privacy", "ms-settings:privacy-camera", "webcam", "permission"),
    uri!("Microphone privacy", "Privacy", "ms-settings:privacy-microphone", "mic", "permission"),
    uri!("Activity history", "Privacy", "ms-settings:privacy-activity", "timeline", "history"),
    uri!("Notification privacy", "Privacy", "ms-settings:privacy-notifications", "lock screen", "permission"),
    uri!("Speech privacy", "Privacy", "ms-settings:privacy-speech", "voice", "permission"),
    // Windows Update
    uri!("Windows Update", "Update", "ms-settings:windowsupdate", "update", "patch", "security"),
    uri!("Update history", "Update", "ms-settings:windowsupdate-history", "update", "installed"),
    uri!("Advanced update options", "Update", "ms-settings:windowsupdate-advancedoptions", "update", "delivery optimization"),
    uri!("Optional updates", "Update", "ms-settings:windowsupdate-optionalupdates", "driver", "update"),
    uri!("Restart options", "Update", "ms-settings:windowsupdate-restartoptions", "update", "reboot"),
    uri!("Pause updates", "Update", "ms-settings:windowsupdate-pause", "update", "defer"),
    uri!("Windows Insider", "Update", "ms-settings:windowsinsider", "beta", "preview", "update"),
    // Devices
    uri!("Bluetooth & devices", "Devices", "ms-settings:bluetooth", "bluetooth", "pair", "wireless"),
    uri!("Printers & scanners", "Devices", "ms-settings:printers", "print", "scanner", "queue"),
    uri!("Connected devices", "Devices", "ms-settings:connecteddevices", "usb", "phone", "peripherals"),
    uri!("Devices", "Devices", "ms-settings:devices", "hardware", "peripherals"),
    uri!("Pen & Windows Ink", "Devices", "ms-settings:pen", "stylus", "handwriting"),
    uri!("Cameras", "Devices", "ms-settings:cameras", "webcam", "camera"),
    uri!("USB", "Devices", "ms-settings:usb", "devices", "connection"),
    uri!("Mouse & touchpad", "Devices", "ms-settings:mousetouchpad", "pointer", "scroll", "cursor"),
    tool!("Mouse control panel", "Devices", "main.cpl", "pointer", "cursor", "buttons"),
    // System
    uri!("About", "System", "ms-settings:about", "version", "build", "hardware", "specs"),
    uri!("System", "System", "ms-settings:system", "overview"),
    uri!("Multitasking", "System", "ms-settings:multitasking", "snap", "virtual desktop", "alt tab"),
    uri!("Clipboard", "System", "ms-settings:clipboard", "copy", "paste", "history"),
    uri!("Notifications", "System", "ms-settings:notifications", "toast", "alerts"),
    uri!("Focus assist", "System", "ms-settings:focusassist", "do not disturb", "quiet hours"),
    uri!("Power & sleep", "System", "ms-settings:powersleep", "battery", "shutdown", "screen timeout"),
    uri!("Storage Sense", "System", "ms-settings:storagesense", "disk", "cleanup", "space"),
    uri!("Storage spaces", "System", "ms-settings:storagespaces", "pool", "disk", "raid"),
    uri!("Developer settings", "System", "ms-settings:developers", "developer mode", "debug", "terminal"),
    uri!("Recovery", "System", "ms-settings:recovery", "reset", "restore", "advanced startup"),
    uri!("Activation", "System", "ms-settings:activation", "license", "product key"),
    uri!("Nearby sharing", "System", "ms-settings:nearshare", "share", "devices"),
    uri!("Shared experiences", "System", "ms-settings:shared-experiences", "nearby", "remote"),
    uri!("Remote Desktop", "System", "ms-settings:remotedesktop", "rdp", "remote"),
    uri!("Search settings", "System", "ms-settings:search", "index", "cortana", "search"),
    uri!("Search permissions", "System", "ms-settings:search-permissions", "index", "privacy"),
    uri!("Windows Security", "System", "ms-settings:windowsdefender", "defender", "antivirus", "firewall", "protection"),
    uri!("Windows Backup", "System", "ms-settings:backup", "backup", "restore", "onedrive"),
    uri!("Manage apps", "System", "ms-settings:manage-apps", "apps", "aliases"),
    // Power
    uri!("Battery saver", "Power", "ms-settings:batterysaver", "battery", "power"),
    uri!("Battery", "Power", "ms-settings:battery", "charge", "power"),
    tool!("Power Options", "Power", "powercfg.cpl", "plan", "sleep", "hibernate", "battery"),
    // Storage & disks
    tool!("Disk Management", "Storage", "diskmgmt.msc", "partition", "volume", "drive"),
    tool!("Device Manager", "System", "devmgmt.msc", "drivers", "hardware", "devices"),
    // Tools
    tool!("Services", "Tools", "services.msc", "background services", "processes"),
    tool!("Event Viewer", "Tools", "eventvwr.msc", "logs", "events", "errors"),
    tool!("Computer Management", "Tools", "compmgmt.msc", "admin", "management"),
    tool!("Task Scheduler", "Tools", "taskschd.msc", "scheduled tasks", "automation"),
    tool!("Performance Monitor", "Tools", "perfmon.msc", "perfmon", "counters", "performance"),
    tool!("Resource Monitor", "Tools", "resmon.exe", "cpu", "memory", "disk", "network"),
    tool!("System Information", "Tools", "msinfo32.exe", "specs", "hardware", "diagnostics"),
    tool!("System Properties", "Tools", "sysdm.cpl", "environment variables", "performance", "computer name"),
    tool!("Windows Firewall", "Tools", "firewall.cpl", "network", "security", "defender"),
    tool!("User Accounts", "Tools", "netplwiz.exe", "password", "login", "users"),
    tool!("System Configuration", "Tools", "msconfig.exe", "boot", "services", "startup"),
    tool!("Registry Editor", "Tools", "regedit.exe", "registry", "regedit", "advanced"),
];

/// Build searchable setting items. Order follows the table, which is grouped
/// by category for predictable results.
pub fn items() -> Vec<SearchItem> {
    SETTINGS
        .iter()
        .map(|def| {
            let slug: String = def
                .title
                .chars()
                .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
                .collect();
            let (action, detail) = match def.target {
                Target::Uri(uri) => (Action::OpenUri(uri.to_string()), uri),
                Target::Shell(cmd) => (Action::OpenPath(PathBuf::from(cmd)), cmd),
            };
            let is_uri = matches!(def.target, Target::Uri(_));
            let subtitle = if is_uri {
                format!("Setting · {}", def.category)
            } else {
                format!("Tool · {}", def.category)
            };
            let mut keywords: Vec<String> = def.keywords.iter().map(|k| k.to_string()).collect();
            keywords.push(def.category.to_ascii_lowercase());
            keywords.push(detail.to_ascii_lowercase());
            SearchItem::new(
                format!("setting:{slug}"),
                def.title,
                subtitle,
                Source::Setting,
                action,
            )
            .with_keywords(keywords)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_entry_has_unique_id_and_sane_target() {
        let items = items();
        assert!(items.len() >= 80, "expected a broad catalog, got {}", items.len());
        let ids: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.len(), items.len(), "duplicate setting ids");
        for item in &items {
            assert!(item.source == Source::Setting);
            match &item.action {
                Action::OpenUri(uri) => assert!(uri.contains(':'), "{uri}"),
                Action::OpenPath(path) => assert!(!path.as_os_str().is_empty()),
                Action::SetQuery(query) => assert!(!query.is_empty()),
            }
        }
    }

    #[test]
    fn display_setting_exists_with_aliases() {
        let items = items();
        let display = items.iter().find(|i| i.title == "Display").unwrap();
        assert_eq!(display.action, Action::OpenUri("ms-settings:display".into()));
        assert!(display.keywords.iter().any(|k| k == "brightness"));
    }
}
