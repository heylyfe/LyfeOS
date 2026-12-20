use jarvis_core::diagnostics::{parse_linux_status, windows_memory};

const STATUS: &str = "Name:\tllama-server\nVmPeak:\t 3000000 kB\nVmSize:\t 2900000 kB\nVmHWM:\t 1300000 kB\nVmRSS:\t 1200000 kB\nRssAnon:\t  200000 kB\nRssFile:\t  999000 kB\nRssShmem:\t    1000 kB\nThreads:\t8\n";

#[test]
fn linux_private_memory_is_anonymous_rss_not_total_rss() {
    let memory = parse_linux_status(STATUS);
    assert_eq!(memory.resident_bytes, Some(1_200_000 * 1024));
    assert_eq!(memory.private_bytes, Some(200_000 * 1024));
    assert_eq!(memory.shared_bytes, Some(1_000_000 * 1024));
    assert_eq!(memory.peak_resident_bytes, Some(1_300_000 * 1024));
    assert_ne!(memory.private_bytes, memory.resident_bytes);
}

#[test]
fn linux_without_rss_split_reports_unknown_private_memory() {
    let old_kernel = "VmRSS:\t 1200000 kB\nVmHWM:\t 1300000 kB\n";
    let memory = parse_linux_status(old_kernel);
    assert_eq!(memory.resident_bytes, Some(1_200_000 * 1024));
    assert_eq!(memory.private_bytes, None);
    assert_eq!(memory.shared_bytes, None);

    let partial = "VmRSS:\t 1200000 kB\nRssAnon:\t 200000 kB\n";
    let memory = parse_linux_status(partial);
    assert_eq!(
        memory.private_bytes, None,
        "half a split must not be trusted"
    );
}

#[test]
fn windows_private_memory_is_commit_charge_not_working_set() {
    let memory = windows_memory(1_200, 1_300, 200);
    assert_eq!(memory.resident_bytes, Some(1_200));
    assert_eq!(memory.private_bytes, Some(200));
    assert_eq!(memory.shared_bytes, Some(1_000));

    let paged_out = windows_memory(100, 1_300, 500);
    assert_eq!(paged_out.private_bytes, Some(500));
    assert_eq!(paged_out.shared_bytes, Some(0));
}

#[cfg(target_os = "linux")]
#[test]
fn real_linux_process_split_adds_up_to_rss() {
    let memory = jarvis_core::diagnostics::current_process_memory();
    let private = memory.private_bytes.expect("RssAnon on Linux >= 4.5");
    let shared = memory.shared_bytes.expect("RssFile + RssShmem");
    let resident = memory.resident_bytes.expect("VmRSS");
    assert!(private > 0);
    assert!(shared > 0, "the test binary itself is file-backed");
    assert!(private < resident);
    // The kernel samples each counter separately; allow a little drift.
    let sum = private + shared;
    let drift = sum.abs_diff(resident);
    assert!(drift <= 4 * 1024 * 1024, "split {sum} vs rss {resident}");
}
