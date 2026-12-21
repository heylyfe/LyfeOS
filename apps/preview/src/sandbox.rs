use crate::PreviewError;
use std::net::SocketAddr;

pub(crate) fn initialize(
    memory_bytes: u64,
    cpu_seconds: u64,
    svg_fonts: bool,
) -> Result<(), PreviewError> {
    #[cfg(target_os = "linux")]
    {
        initialize_linux(memory_bytes, cpu_seconds, svg_fonts)
    }
    #[cfg(target_os = "windows")]
    {
        crate::windows_sandbox::initialize_worker(memory_bytes, cpu_seconds, svg_fonts)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (memory_bytes, cpu_seconds, svg_fonts);
        Err(PreviewError::SandboxUnavailable(
            "this target has no Preview worker sandbox backend".to_string(),
        ))
    }
}

#[cfg(target_os = "linux")]
fn initialize_linux(
    memory_bytes: u64,
    cpu_seconds: u64,
    svg_fonts: bool,
) -> Result<(), PreviewError> {
    rlimit::Resource::AS
        .set(memory_bytes, memory_bytes)
        .map_err(|error| PreviewError::SandboxUnavailable(error.to_string()))?;
    rlimit::Resource::CPU
        .set(cpu_seconds, cpu_seconds.saturating_add(1))
        .map_err(|error| PreviewError::SandboxUnavailable(error.to_string()))?;
    if svg_fonts {
        crate::image_preview::initialize_svg_fonts();
    }
    apply_seccomp()
}

pub(crate) fn self_test(
    memory_bytes: u64,
    cpu_seconds: u64,
    network_target: Option<SocketAddr>,
) -> Result<(), PreviewError> {
    #[cfg(target_os = "linux")]
    {
        self_test_linux(memory_bytes, cpu_seconds, network_target)
    }
    #[cfg(target_os = "windows")]
    {
        crate::windows_sandbox::self_test(memory_bytes, cpu_seconds, network_target)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (memory_bytes, cpu_seconds, network_target);
        Err(PreviewError::SandboxUnavailable(
            "sandbox self-test is unavailable on this target".to_string(),
        ))
    }
}

#[cfg(target_os = "linux")]
fn self_test_linux(
    memory_bytes: u64,
    cpu_seconds: u64,
    network_target: Option<SocketAddr>,
) -> Result<(), PreviewError> {
    let memory = rlimit::Resource::AS
        .get()
        .map_err(|error| PreviewError::SandboxUnavailable(error.to_string()))?;
    if memory != (memory_bytes, memory_bytes) {
        return Err(PreviewError::SandboxUnavailable(
            "address-space limit was not applied".to_string(),
        ));
    }
    let cpu = rlimit::Resource::CPU
        .get()
        .map_err(|error| PreviewError::SandboxUnavailable(error.to_string()))?;
    if cpu.0 != cpu_seconds {
        return Err(PreviewError::SandboxUnavailable(
            "CPU limit was not applied".to_string(),
        ));
    }
    if let Ok(mut child) = std::process::Command::new("/bin/true").spawn() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(PreviewError::SandboxUnavailable(
            "child process creation succeeded after lockdown".to_string(),
        ));
    }
    if std::fs::read("/etc/passwd").is_ok() {
        return Err(PreviewError::SandboxUnavailable(
            "file read succeeded after lockdown".to_string(),
        ));
    }
    if std::net::UdpSocket::bind("127.0.0.1:0").is_ok() {
        return Err(PreviewError::SandboxUnavailable(
            "socket creation succeeded after lockdown".to_string(),
        ));
    }
    if let Some(target) = network_target {
        if std::net::TcpStream::connect_timeout(&target, std::time::Duration::from_millis(250))
            .is_ok()
        {
            return Err(PreviewError::SandboxUnavailable(
                "loopback TCP connection succeeded after lockdown".to_string(),
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn apply_seccomp() -> Result<(), PreviewError> {
    use seccompiler::{SeccompAction, SeccompFilter, SeccompRule};
    use std::collections::BTreeMap;

    let syscalls = [
        libc::SYS_read,
        libc::SYS_readv,
        libc::SYS_write,
        libc::SYS_writev,
        libc::SYS_close,
        libc::SYS_fstat,
        libc::SYS_lseek,
        libc::SYS_mmap,
        libc::SYS_mprotect,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        libc::SYS_brk,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_futex,
        libc::SYS_set_robust_list,
        libc::SYS_set_tid_address,
        libc::SYS_rseq,
        libc::SYS_getpid,
        libc::SYS_gettid,
        libc::SYS_clock_gettime,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_sched_yield,
        libc::SYS_sched_getaffinity,
        libc::SYS_exit,
        libc::SYS_exit_group,
        libc::SYS_getrandom,
        libc::SYS_uname,
        libc::SYS_prlimit64,
        libc::SYS_membarrier,
    ];
    let rules: BTreeMap<i64, Vec<SeccompRule>> = syscalls
        .into_iter()
        .map(|syscall| (syscall, Vec::new()))
        .collect();
    let architecture: seccompiler::TargetArch =
        std::env::consts::ARCH.try_into().map_err(|_| {
            PreviewError::SandboxUnavailable("unsupported Linux architecture".to_string())
        })?;
    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Errno(libc::EPERM as u32),
        SeccompAction::Allow,
        architecture,
    )
    .map_err(|error| PreviewError::SandboxUnavailable(error.to_string()))?;
    let program: seccompiler::BpfProgram =
        filter
            .try_into()
            .map_err(|error: seccompiler::BackendError| {
                PreviewError::SandboxUnavailable(error.to_string())
            })?;
    seccompiler::apply_filter(&program)
        .map_err(|error| PreviewError::SandboxUnavailable(error.to_string()))
}
