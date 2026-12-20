use sandbox_core::policy::*;

const WT: &str = r"D:\LyfeOS\sandbox\work\demo";

#[test]
fn default_profiles_are_valid() {
    assert_eq!(Profile::standard("std", WT).validate(), vec![]);
    let strict = Profile::strict("strict", r"D:\src\repo", r"D:\LyfeOS\sandbox\scratch\s1");
    assert_eq!(strict.validate(), vec![]);
}

#[test]
fn standard_defaults_match_the_design() {
    let p = Profile::standard("std", WT);
    assert_eq!(p.caps, Caps::STANDARD);
    assert_eq!(p.caps.cpu_percent, 50);
    assert_eq!(p.caps.memory_mib, 4096);
    assert_eq!(p.network, NetworkPolicy::Off);
    assert_eq!(p.gpu, GpuChoice::Igpu);
    assert!(!p.clipboard);
    assert_eq!(p.fs.len(), 1);
    assert_eq!(p.fs[0].access, FsAccess::Write);
}

#[test]
fn strict_defaults_match_the_design() {
    let p = Profile::strict("s", r"D:\src", r"D:\scratch");
    assert_eq!(p.kind, ProfileKind::Strict);
    assert_eq!(p.caps.cpu_percent, 25);
    assert_eq!(p.caps.memory_mib, 2048);
    assert_eq!(p.gpu, GpuChoice::None);
    assert!(!p.inference);
    let writable: Vec<_> =
        p.fs.iter()
            .filter(|g| g.access == FsAccess::Write)
            .collect();
    assert_eq!(writable.len(), 1);
    assert_eq!(writable[0].path, r"D:\scratch");
}

#[test]
fn strict_refuses_network_gpu_clipboard_and_extra_writes() {
    let mut p = Profile::strict("s", r"D:\src", r"D:\scratch");
    p.network = NetworkPolicy::On;
    p.gpu = GpuChoice::Igpu;
    p.clipboard = true;
    p.fs.push(FsGrant {
        path: r"D:\other".into(),
        access: FsAccess::Write,
    });
    p.caps.cpu_percent = 80;
    let v = p.validate();
    assert!(v.contains(&PolicyViolation::StrictNetwork));
    assert!(v.contains(&PolicyViolation::StrictGpu));
    assert!(v.contains(&PolicyViolation::StrictClipboard));
    assert!(v.contains(&PolicyViolation::StrictMultipleWritablePaths(2)));
    assert!(v.contains(&PolicyViolation::StrictCapsAboveDefault));
}

#[test]
fn whole_drives_and_relative_paths_are_refused() {
    for bad in [r"D:\", "D:", "C:/", "/"] {
        let mut p = Profile::standard("std", WT);
        p.fs.push(FsGrant {
            path: bad.into(),
            access: FsAccess::Read,
        });
        assert!(
            p.validate()
                .contains(&PolicyViolation::WholeDrive(bad.into())),
            "{bad}"
        );
    }
    let mut p = Profile::standard("std", WT);
    p.fs.push(FsGrant {
        path: r"work\repo".into(),
        access: FsAccess::Read,
    });
    assert!(p
        .validate()
        .contains(&PolicyViolation::RelativePath(r"work\repo".into())));
}

#[test]
fn caps_out_of_range_are_refused() {
    let mut p = Profile::standard("std", WT);
    p.caps.cpu_percent = 0;
    p.caps.memory_mib = 10;
    p.caps.max_processes = 0;
    let v = p.validate();
    assert!(v.contains(&PolicyViolation::CpuOutOfRange(0)));
    assert!(v.contains(&PolicyViolation::MemoryTooSmall(10)));
    assert!(v.contains(&PolicyViolation::NoProcessesAllowed));
    p.caps.cpu_percent = 101;
    assert!(p.validate().contains(&PolicyViolation::CpuOutOfRange(101)));
}

#[test]
fn gaming_mode_only_tightens() {
    let mut p = Profile::standard("std", WT);
    p.gpu = GpuChoice::Dgpu;
    p.network = NetworkPolicy::On;
    let g = p.for_gaming_mode();
    assert_eq!(g.caps.cpu_percent, Caps::GAMING_STANDARD_CPU);
    assert_eq!(g.gpu, GpuChoice::Igpu);
    assert_eq!(
        g.caps.net_bytes_per_sec,
        Some(Caps::GAMING_NET_BYTES_PER_SEC)
    );
    assert_eq!(g.caps.memory_mib, p.caps.memory_mib);

    // A cap already below the gaming value is kept.
    let mut low = Profile::standard("std", WT);
    low.caps.cpu_percent = 3;
    assert_eq!(low.for_gaming_mode().caps.cpu_percent, 3);

    let s = Profile::strict("s", r"D:\src", r"D:\scratch").for_gaming_mode();
    assert_eq!(s.caps.cpu_percent, Caps::GAMING_STRICT_CPU);
    assert_eq!(s.caps.net_bytes_per_sec, Some(0));
}

#[test]
fn tools_must_exist_and_network_tools_need_network() {
    let mut p = Profile::standard("std", WT);
    p.tools.push("not-a-tool".into());
    p.tools.push("obscura".into());
    let v = p.validate();
    assert!(v.contains(&PolicyViolation::UnknownTool("not-a-tool".into())));
    assert!(v.contains(&PolicyViolation::ToolNeedsNetwork("obscura".into())));

    let mut s = Profile::strict("s", r"D:\src", r"D:\scratch");
    s.tools.push("obscura".into());
    assert!(s
        .validate()
        .contains(&PolicyViolation::StrictNetworkTool("obscura".into())));
}

#[test]
fn allowlist_patterns_are_checked() {
    let mut p = Profile::standard("std", WT);
    p.network = NetworkPolicy::Allowlist(vec!["*.crates.io".into(), "*".into(), "10.0.0.1".into()]);
    let v = p.validate();
    assert!(!v.contains(&PolicyViolation::BadHostPattern("*.crates.io".into())));
    assert!(v.contains(&PolicyViolation::BadHostPattern("*".into())));
    assert!(v.contains(&PolicyViolation::BadHostPattern("10.0.0.1".into())));
}

#[test]
fn profiles_round_trip_as_json() {
    let p = Profile::standard("std", WT);
    let text = serde_json::to_string_pretty(&p).unwrap();
    let back: Profile = serde_json::from_str(&text).unwrap();
    assert_eq!(p, back);
    assert!(text.contains("\"kind\": \"standard\""));
}
