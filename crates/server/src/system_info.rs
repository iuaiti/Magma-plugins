use std::sync::OnceLock;
use std::time::{Duration, Instant};

const DEVELOPMENT_BUILD: &str = "development";

static STARTED: OnceLock<Instant> = OnceLock::new();

pub fn mark_start() {
    STARTED.get_or_init(Instant::now);
}

pub fn uptime() -> Duration {
    STARTED.get().map_or(Duration::ZERO, Instant::elapsed)
}

pub fn build() -> &'static str {
    option_env!("MAGMA_BUILD")
        .or(option_env!("CALCITE_BUILD"))
        .unwrap_or(DEVELOPMENT_BUILD)
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(0, usize::from)
}

#[cfg(unix)]
mod platform {
    use std::fs;

    const OS_RELEASE: &str = "/etc/os-release";
    const KERNEL: &str = "/proc/sys/kernel/osrelease";
    const STATUS: &str = "/proc/self/status";
    #[cfg(feature = "gui")]
    const MEMINFO: &str = "/proc/meminfo";
    const HOSTNAME: &str = "/etc/hostname";
    const PRETTY_NAME: &str = "PRETTY_NAME=";
    const RESIDENT: &str = "VmRSS:";
    #[cfg(feature = "gui")]
    const TOTAL: &str = "MemTotal:";

    pub fn distribution() -> String {
        fs::read_to_string(OS_RELEASE)
            .ok()
            .and_then(|release| release.lines().find_map(|line| line.strip_prefix(PRETTY_NAME).map(|name| name.trim_matches('"').to_owned())))
            .unwrap_or_else(|| std::env::consts::OS.to_owned())
    }

    pub fn kernel() -> String {
        fs::read_to_string(KERNEL).ok().and_then(|text| text.lines().next().map(str::to_owned)).unwrap_or_default()
    }

    pub fn resident_kilobytes() -> u64 {
        kilobytes_field(STATUS, RESIDENT)
    }

    #[cfg(feature = "gui")]
    pub fn total_kilobytes() -> u64 {
        kilobytes_field(MEMINFO, TOTAL)
    }

    pub fn host_name() -> String {
        fs::read_to_string(HOSTNAME).map(|name| name.trim().to_owned()).unwrap_or_default()
    }

    fn kilobytes_field(file: &str, name: &str) -> u64 {
        fs::read_to_string(file)
            .ok()
            .and_then(|text| text.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next()?.parse().ok()))
            .unwrap_or(0)
    }
}

#[cfg(windows)]
mod platform {
    use windows::System::Diagnostics::ProcessDiagnosticInfo;
    #[cfg(feature = "gui")]
    use windows::System::Diagnostics::SystemDiagnosticInfo;
    use windows_registry::LOCAL_MACHINE;

    const KILOBYTE: u64 = 1024;
    const WINDOWS: &str = "Windows";
    const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const PRODUCT_NAME: &str = "ProductName";
    const BUILD_NUMBER: &str = "CurrentBuildNumber";
    const FIRST_WINDOWS_ELEVEN_BUILD: u32 = 22_000;
    const WINDOWS_TEN: &str = "Windows 10 ";
    const WINDOWS_ELEVEN: &str = "Windows 11 ";

    fn current_version(name: &str) -> Option<String> {
        LOCAL_MACHINE.open(CURRENT_VERSION).and_then(|key| key.get_string(name)).ok()
    }

    pub fn distribution() -> String {
        let Some(product) = current_version(PRODUCT_NAME) else { return WINDOWS.to_owned() };
        let eleven = kernel().parse::<u32>().is_ok_and(|build| build >= FIRST_WINDOWS_ELEVEN_BUILD);
        if eleven { product.replace(WINDOWS_TEN, WINDOWS_ELEVEN) } else { product }
    }

    pub fn kernel() -> String {
        current_version(BUILD_NUMBER).unwrap_or_default()
    }

    pub fn resident_kilobytes() -> u64 {
        ProcessDiagnosticInfo::GetForCurrentProcess()
            .and_then(|process| process.MemoryUsage())
            .and_then(|usage| usage.GetReport())
            .and_then(|report| report.WorkingSetSizeInBytes())
            .map_or(0, |bytes| bytes / KILOBYTE)
    }

    #[cfg(feature = "gui")]
    pub fn total_kilobytes() -> u64 {
        SystemDiagnosticInfo::GetForCurrentSystem()
            .and_then(|system| system.MemoryUsage())
            .and_then(|usage| usage.GetReport())
            .and_then(|report| report.TotalPhysicalSizeInBytes())
            .map_or(0, |bytes| bytes / KILOBYTE)
    }

    pub fn host_name() -> String {
        gethostname::gethostname().to_string_lossy().into_owned()
    }
}

pub use platform::{distribution, host_name, kernel, resident_kilobytes};
#[cfg(feature = "gui")]
pub use platform::total_kilobytes;
