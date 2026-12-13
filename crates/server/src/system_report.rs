use calcite_data::{VERSION_ID, VERSION_NAME};

use crate::system_info;

const HEADER: &str = "-- System Details --\nDetails:";
const MEBIBYTE: f64 = 1_048_576.0;
const NO_PATH: &str = "<path not set>";
const NO_FILE: &str = "<no such file>";
const STORAGE_PATHS: [&str; 3] = ["jna.tmpdir", "org.lwjgl.system.SharedLibraryExtractPath", "io.netty.native.workdir"];

pub struct SystemReport {
    entries: Vec<(String, String)>,
}

impl SystemReport {
    pub fn new() -> SystemReport {
        let mut report = SystemReport { entries: Vec::new() };
        report.set("Minecraft Version", VERSION_NAME);
        report.set("Minecraft Version ID", VERSION_ID);
        report.set("Operating System", format!("{} ({}) version {}", std::env::consts::OS, std::env::consts::ARCH, system_info::kernel()));
        report.set("Magma Plugin Build", system_info::build());
        report.set("CPUs", system_info::cores().to_string());
        platform::hardware(&mut report);
        for id in STORAGE_PATHS {
            report.set(&storage_key(id), NO_PATH);
        }
        report.storage("java.io.tmpdir", &std::env::temp_dir());
        report.storage("workdir", std::path::Path::new("."));
        report.set("Operating System Version", system_info::distribution());
        platform::process(&mut report);
        report
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.entries.push((key.to_owned(), value.into()));
    }

    fn storage(&mut self, id: &str, path: &std::path::Path) {
        let value = match platform::space(path) {
            Some((available, total)) => format!("available: {}, total: {}", mebibytes(available), mebibytes(total)),
            None => NO_FILE.to_owned(),
        };
        self.set(&storage_key(id), value);
    }

    pub fn crash_section(&self) -> String {
        let mut out = String::from(HEADER);
        for (key, value) in &self.entries {
            out.push_str(&format!("\n\t{key}: {value}"));
        }
        out
    }

    pub fn lines(&self) -> String {
        self.entries.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join("\n")
    }
}

pub fn usable_space(path: &std::path::Path) -> Option<u64> {
    platform::space(path).map(|(available, _)| available)
}

fn storage_key(id: &str) -> String {
    format!("Space in storage for {id} (MiB)")
}

fn mebibytes(bytes: u64) -> String {
    format!("{:.2}", bytes as f64 / MEBIBYTE)
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use super::SystemReport;

    const CPUINFO: &str = "/proc/cpuinfo";
    const MEMINFO: &str = "/proc/meminfo";
    const STATUS: &str = "/proc/self/status";
    const STAT: &str = "/proc/self/stat";
    const UPTIME: &str = "/proc/uptime";
    const CLOCK_TICKS: f64 = 100.0;
    const KIBIBYTES_PER_MEBIBYTE: f64 = 1024.0;
    const UNKNOWN: &str = "unknown";
    const STAT_FIELDS_AFTER_NAME: usize = 2;
    const USER_TIME: usize = 13;
    const KERNEL_TIME: usize = 14;
    const START_TIME: usize = 21;

    fn field<'a>(block: &'a str, name: &str) -> Option<&'a str> {
        block.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == name).then(|| value.trim())
        })
    }

    pub fn hardware(report: &mut SystemReport) {
        let cpuinfo = fs::read_to_string(CPUINFO).unwrap_or_default();
        let processors: Vec<&str> = cpuinfo.split("\n\n").filter(|block| field(block, "processor").is_some()).collect();
        let first = processors.first().copied().unwrap_or_default();
        let vendor = field(first, "vendor_id").unwrap_or_default();
        let name = field(first, "model name").unwrap_or_default();
        let family = if vendor.contains("Intel") { "Intel64" } else if vendor.contains("AMD") { "AMD64" } else { std::env::consts::ARCH };
        let identifier = format!(
            "{family} Family {} Model {} Stepping {}",
            field(first, "cpu family").unwrap_or_default(),
            field(first, "model").unwrap_or_default(),
            field(first, "stepping").unwrap_or_default()
        );
        let gigahertz = name
            .rsplit_once('@')
            .and_then(|(_, speed)| speed.trim().strip_suffix("GHz")?.parse::<f64>().ok())
            .or_else(|| field(first, "cpu MHz")?.parse::<f64>().ok().map(|megahertz| megahertz / 1000.0))
            .unwrap_or(-1.0);
        let packages: BTreeSet<&str> = processors.iter().filter_map(|block| field(block, "physical id")).collect();
        let cores: BTreeSet<(&str, &str)> = processors.iter().filter_map(|block| Some((field(block, "physical id")?, field(block, "core id")?))).collect();
        report.set("Processor Vendor", vendor);
        report.set("Processor Name", name);
        report.set("Identifier", identifier);
        report.set("Microarchitecture", UNKNOWN);
        report.set("Frequency (GHz)", format!("{gigahertz:.2}"));
        report.set("Number of physical packages", packages.len().max(1).to_string());
        report.set("Number of physical CPUs", if cores.is_empty() { processors.len() } else { cores.len() }.to_string());
        report.set("Number of logical CPUs", processors.len().to_string());
        let meminfo = fs::read_to_string(MEMINFO).unwrap_or_default();
        let kibibytes = |name: &str| field(&meminfo, name).and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
        let swap_total = kibibytes("SwapTotal");
        report.set("Virtual memory max (MiB)", kibibytes_as_mebibytes(kibibytes("CommitLimit")));
        report.set("Virtual memory used (MiB)", kibibytes_as_mebibytes(kibibytes("Committed_AS")));
        report.set("Swap memory total (MiB)", kibibytes_as_mebibytes(swap_total));
        report.set("Swap memory used (MiB)", kibibytes_as_mebibytes(swap_total.saturating_sub(kibibytes("SwapFree"))));
    }

    pub fn space(path: &Path) -> Option<(u64, u64)> {
        let stats = rustix::fs::statvfs(path).ok()?;
        Some((stats.f_bavail * stats.f_frsize, stats.f_blocks * stats.f_frsize))
    }

    pub fn process(report: &mut SystemReport) {
        report.set("Process Elevated", rustix::process::geteuid().is_root().to_string());
        if let Some(loads) = loads() {
            report.set("Process Loads", loads);
        }
        let status = fs::read_to_string(STATUS).unwrap_or_default();
        let kibibytes = |name: &str| field(&status, name).and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
        report.set("Process Virtual Size (MiB)", kibibytes_as_mebibytes(kibibytes("VmSize")));
        report.set("Process Resident Size (MiB)", kibibytes_as_mebibytes(kibibytes("VmRSS")));
    }

    fn loads() -> Option<String> {
        let stat = fs::read_to_string(STAT).ok()?;
        let after_name = stat.rsplit_once(')')?.1;
        let fields: Vec<&str> = after_name.split_whitespace().collect();
        let seconds = |index: usize| -> Option<f64> { Some(fields.get(index - STAT_FIELDS_AFTER_NAME)?.parse::<f64>().ok()? / CLOCK_TICKS) };
        let (user, kernel, started) = (seconds(USER_TIME)?, seconds(KERNEL_TIME)?, seconds(START_TIME)?);
        let boot_uptime: f64 = fs::read_to_string(UPTIME).ok()?.split_whitespace().next()?.parse().ok()?;
        let up = boot_uptime - started;
        let total = user + kernel;
        Some(format!(
            "Uptime: {up:.0}s, user: {user:.0}s ({:.2}%), kernel: {kernel:.0}s ({:.2}%), total: {total:.0}s ({:.2}%)",
            user / up * 100.0,
            kernel / up * 100.0,
            total / up * 100.0
        ))
    }

    fn kibibytes_as_mebibytes(kibibytes: u64) -> String {
        format!("{:.2}", kibibytes as f64 / KIBIBYTES_PER_MEBIBYTE)
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use std::path::Path;

    use super::SystemReport;

    pub fn hardware(_: &mut SystemReport) {}

    pub fn space(_: &Path) -> Option<(u64, u64)> {
        None
    }

    pub fn process(_: &mut SystemReport) {}
}
