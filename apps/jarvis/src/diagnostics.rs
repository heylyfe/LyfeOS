#[cfg(target_os = "linux")]
use std::fs;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessMemory {
    /// Total resident set (working set on Windows). Includes file-backed pages
    /// such as a memory-mapped GGUF model and shared libraries, so it is NOT
    /// the process's private memory.
    pub resident_bytes: Option<u64>,
    /// Memory only this process can use and that the OS cannot drop without
    /// swapping: anonymous resident pages on Linux (`RssAnon`), private commit
    /// charge on Windows (`PrivateUsage`).
    pub private_bytes: Option<u64>,
    /// Resident memory that is file-backed or shareable (mapped model weights,
    /// libraries, shared memory). The OS can reclaim or share it.
    pub shared_bytes: Option<u64>,
    pub peak_resident_bytes: Option<u64>,
    pub virtual_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessCpuTime {
    pub user: Duration,
    pub kernel: Duration,
}

impl ProcessCpuTime {
    pub fn total(self) -> Duration {
        self.user.saturating_add(self.kernel)
    }
}

pub fn current_process_memory() -> ProcessMemory {
    process_memory(std::process::id())
}

pub fn process_memory(pid: u32) -> ProcessMemory {
    platform_memory(pid)
}

pub fn process_cpu_time(pid: u32) -> Option<ProcessCpuTime> {
    platform_cpu_time(pid)
}

#[cfg(target_os = "linux")]
fn platform_memory(pid: u32) -> ProcessMemory {
    let Ok(status) = fs::read_to_string(format!("/proc/{pid}/status")) else {
        return ProcessMemory::default();
    };
    parse_linux_status(&status)
}

/// Parses `/proc/<pid>/status`. Private memory is `RssAnon`; shared memory is
/// `RssFile + RssShmem`. Both stay `None` if the kernel does not report the
/// split (Linux < 4.5), so callers fail closed instead of guessing from RSS.
pub fn parse_linux_status(status: &str) -> ProcessMemory {
    let mut memory = ProcessMemory::default();
    let mut rss_file = None;
    let mut rss_shmem = None;
    for line in status.lines() {
        let mut fields = line.split_whitespace();
        let key = fields.next().unwrap_or_default();
        let value = fields.next().and_then(|value| value.parse::<u64>().ok());
        let Some(value) = value.map(|value| value.saturating_mul(1024)) else {
            continue;
        };
        match key {
            "VmRSS:" => memory.resident_bytes = Some(value),
            "VmHWM:" => memory.peak_resident_bytes = Some(value),
            "VmSize:" => memory.virtual_bytes = Some(value),
            "RssAnon:" => memory.private_bytes = Some(value),
            "RssFile:" => rss_file = Some(value),
            "RssShmem:" => rss_shmem = Some(value),
            _ => {}
        }
    }
    if let (Some(file), Some(shmem)) = (rss_file, rss_shmem) {
        memory.shared_bytes = Some(file.saturating_add(shmem));
    }
    if memory.shared_bytes.is_none() {
        memory.private_bytes = None;
    }
    memory
}

#[cfg(target_os = "linux")]
fn platform_cpu_time(pid: u32) -> Option<ProcessCpuTime> {
    use std::sync::OnceLock;

    extern "C" {
        fn sysconf(name: i32) -> i64;
    }

    static TICKS_PER_SECOND: OnceLock<u64> = OnceLock::new();
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let closing_paren = stat.rfind(')')?;
    let fields = stat
        .get(closing_paren + 1..)?
        .split_whitespace()
        .collect::<Vec<_>>();
    let user_ticks = fields.get(11)?.parse::<u64>().ok()?;
    let kernel_ticks = fields.get(12)?.parse::<u64>().ok()?;
    let ticks_per_second = *TICKS_PER_SECOND.get_or_init(|| {
        let value = unsafe { sysconf(2) };
        u64::try_from(value)
            .ok()
            .filter(|value| *value > 0)
            .unwrap_or(100)
    });
    Some(ProcessCpuTime {
        user: ticks_duration(user_ticks, ticks_per_second),
        kernel: ticks_duration(kernel_ticks, ticks_per_second),
    })
}

#[cfg(target_os = "linux")]
fn ticks_duration(ticks: u64, ticks_per_second: u64) -> Duration {
    Duration::from_secs(ticks / ticks_per_second)
        + Duration::from_nanos(
            (ticks % ticks_per_second).saturating_mul(1_000_000_000) / ticks_per_second,
        )
}

#[cfg(windows)]
fn platform_memory(pid: u32) -> ProcessMemory {
    use std::{ffi::c_void, mem::size_of};

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            size: u32,
        ) -> i32;
    }

    unsafe {
        let handle = OpenProcess(0x1000, 0, pid);
        if handle.is_null() {
            return ProcessMemory::default();
        }
        let mut counters = ProcessMemoryCounters {
            cb: size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
            private_usage: 0,
        };
        let ok = GetProcessMemoryInfo(
            handle,
            &mut counters,
            size_of::<ProcessMemoryCounters>() as u32,
        );
        CloseHandle(handle);
        if ok == 0 {
            return ProcessMemory::default();
        }
        windows_memory(
            counters.working_set_size as u64,
            counters.peak_working_set_size as u64,
            counters.private_usage as u64,
        )
    }
}

/// Splits Windows counters. `PrivateUsage` (PROCESS_MEMORY_COUNTERS_EX) is the
/// private commit charge, what Task Manager calls "Commit size". The shared
/// figure is the part of the working set that is not private (mostly the
/// mapped model file). It is an estimate: private commit can be paged out, in
/// which case the shared figure is understated, never the private one.
pub fn windows_memory(
    working_set: u64,
    peak_working_set: u64,
    private_usage: u64,
) -> ProcessMemory {
    ProcessMemory {
        resident_bytes: Some(working_set),
        private_bytes: Some(private_usage),
        shared_bytes: Some(working_set.saturating_sub(private_usage)),
        peak_resident_bytes: Some(peak_working_set),
        virtual_bytes: None,
    }
}

#[cfg(windows)]
fn platform_cpu_time(pid: u32) -> Option<ProcessCpuTime> {
    use std::ffi::c_void;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetProcessTimes(
            process: *mut c_void,
            created: *mut FileTime,
            exited: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }

    fn duration(time: FileTime) -> Duration {
        let ticks = ((time.high as u64) << 32) | time.low as u64;
        Duration::from_nanos(ticks.saturating_mul(100))
    }

    unsafe {
        let handle = OpenProcess(0x1000, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut created = FileTime { low: 0, high: 0 };
        let mut exited = FileTime { low: 0, high: 0 };
        let mut kernel = FileTime { low: 0, high: 0 };
        let mut user = FileTime { low: 0, high: 0 };
        let ok = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user);
        CloseHandle(handle);
        (ok != 0).then(|| ProcessCpuTime {
            user: duration(user),
            kernel: duration(kernel),
        })
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_memory(_pid: u32) -> ProcessMemory {
    ProcessMemory::default()
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_cpu_time(_pid: u32) -> Option<ProcessCpuTime> {
    None
}
