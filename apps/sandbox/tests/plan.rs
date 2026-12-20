use sandbox_core::plan::*;
use sandbox_core::policy::*;

const PORTS: BrokerPorts = BrokerPorts {
    egress_proxy: 47001,
    inference: 47002,
};

#[test]
fn ui_constants_match_winnt_h() {
    // Values from the JOBOBJECT_BASIC_UI_RESTRICTIONS documentation.
    assert_eq!(JOB_OBJECT_UILIMIT_HANDLES, 0x1);
    assert_eq!(JOB_OBJECT_UILIMIT_READCLIPBOARD, 0x2);
    assert_eq!(JOB_OBJECT_UILIMIT_WRITECLIPBOARD, 0x4);
    assert_eq!(JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, 0x8);
    assert_eq!(JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, 0x10);
    assert_eq!(JOB_OBJECT_UILIMIT_GLOBALATOMS, 0x20);
    assert_eq!(JOB_OBJECT_UILIMIT_DESKTOP, 0x40);
    assert_eq!(JOB_OBJECT_UILIMIT_EXITWINDOWS, 0x80);
}

#[test]
fn standard_plan() {
    let p = Profile::standard("std", r"D:\w");
    let plan = plan(&p, "S-1234abcd-xyz", PORTS);
    assert_eq!(plan.job.cpu_rate, 5000);
    assert_eq!(plan.job.job_memory_bytes, 4096 * 1024 * 1024);
    assert_eq!(plan.job.active_process_limit, 256);
    assert!(plan.job.kill_on_job_close);
    assert!(!plan.job.allow_breakaway);
    assert_eq!(
        plan.job.ui_restrictions, 0xFF,
        "clipboard off means every UI limit"
    );
    assert_eq!(
        plan.token.account,
        AccountPlan::Persistent(PERSISTENT_ACCOUNT.into())
    );
    assert_eq!(plan.token.integrity, IntegrityLevel::Medium);
    assert!(plan.token.disable_max_privilege);
    assert!(!plan.token.administrator);
    assert_ne!(plan.station.window_station.to_ascii_lowercase(), "winsta0");
    assert_eq!(plan.inference_port, Some(47002));
    assert_eq!(plan.egress_proxy_port, None);
    assert_eq!(
        plan.acl,
        vec![AclGrant {
            path: r"D:\w".into(),
            write: true,
            low_integrity_label: false
        }]
    );
}

#[test]
fn clipboard_grant_lifts_only_clipboard_limits() {
    let mut p = Profile::standard("std", r"D:\w");
    p.clipboard = true;
    let plan = plan(&p, "s1", PORTS);
    assert_eq!(plan.job.ui_restrictions, UI_RESTRICTIONS_BASE);
    assert_eq!(
        plan.job.ui_restrictions & JOB_OBJECT_UILIMIT_DESKTOP,
        JOB_OBJECT_UILIMIT_DESKTOP
    );
}

#[test]
fn strict_plan_is_throwaway_low_integrity() {
    let p = Profile::strict("s", r"D:\src", r"D:\scratch");
    let plan = plan(&p, "Sess-42", PORTS);
    assert!(
        matches!(plan.token.account, AccountPlan::Throwaway(ref n) if n.starts_with("sandbox-strict-"))
    );
    assert_eq!(plan.token.integrity, IntegrityLevel::Low);
    assert_eq!(plan.job.cpu_rate, 2500);
    assert_eq!(plan.inference_port, None);
    let scratch = plan.acl.iter().find(|a| a.path == r"D:\scratch").unwrap();
    assert!(scratch.write && scratch.low_integrity_label);
    let src = plan.acl.iter().find(|a| a.path == r"D:\src").unwrap();
    assert!(!src.write && !src.low_integrity_label);
}

#[test]
fn network_off_blocks_all_non_loopback_both_ways() {
    let p = Profile::standard("std", r"D:\w");
    let plan = plan(&p, "s", PORTS);
    assert!(plan
        .firewall
        .iter()
        .all(|r| r.action == FirewallAction::Block));
    assert!(plan
        .firewall
        .iter()
        .any(|r| r.outbound && r.remote == RemoteScope::NonLoopback));
    assert!(plan
        .firewall
        .iter()
        .any(|r| !r.outbound && r.remote == RemoteScope::NonLoopback));
}

#[test]
fn allowlist_uses_the_proxy_and_still_blocks_direct_egress() {
    let mut p = Profile::standard("std", r"D:\w");
    p.network = NetworkPolicy::Allowlist(vec!["crates.io".into()]);
    let plan = plan(&p, "s", PORTS);
    assert_eq!(plan.egress_proxy_port, Some(47001));
    assert!(plan
        .firewall
        .iter()
        .any(|r| r.outbound && r.action == FirewallAction::Block));
}

#[test]
fn network_on_keeps_only_the_inbound_block() {
    let mut p = Profile::standard("std", r"D:\w");
    p.network = NetworkPolicy::On;
    let plan = plan(&p, "s", PORTS);
    assert!(!plan.firewall.iter().any(|r| r.outbound));
    assert!(plan.firewall.iter().any(|r| !r.outbound));
}

#[test]
fn window_station_name_is_sanitised() {
    let p = Profile::standard("std", r"D:\w");
    let plan = plan(&p, r"..\WinSta0/evil", PORTS);
    assert!(plan
        .station
        .window_station
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-'));
}
