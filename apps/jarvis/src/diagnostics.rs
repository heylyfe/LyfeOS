use std::fs;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessMemory {
    pub resident_bytes: Option<u64>,
    pub peak_resident_bytes: Option<u64>,
    pub virtual_bytes: Option<u64>,
}

pub fn current_process_memory() -> ProcessMemory {
    platform_memory()
}

#[cfg(target_os = "linux")]
fn platform_memory() -> ProcessMemory {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return ProcessMemory::default();
    };
    let mut memory = ProcessMemory::default();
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
            _ => {}
        }
    }
    memory
}

#[cfg(not(target_os = "linux"))]
fn platform_memory() -> ProcessMemory {
    ProcessMemory::default()
}
