//! Readings for the system tab.

use std::collections::HashMap;
use std::time::Duration;

use super::data::net::program;
use super::data::output;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    pub load: u8,
    pub used_mib: u32,
    pub total_mib: u32,
    pub temp: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub mount: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemInfo {
    pub gpu: Option<Gpu>,
    pub disks: Vec<Disk>,
    pub uptime_minutes: u64,
    pub kernel: String,
    /// Programs, biggest first.
    pub top: Vec<Proc>,
    pub memory_total_kib: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Proc {
    pub name: String,
    pub pids: Vec<u32>,
    pub rss_kib: u64,
    /// Share of the whole processor in percent, over the last half second.
    pub cpu: f32,
}

impl Proc {
    /// Killing these would take the session down.
    pub fn vital(&self) -> bool {
        [
            "Hyprland",
            "lokibar",
            "systemd",
            "pipewire",
            "wireplumber",
            "Xwayland",
        ]
        .contains(&self.name.as_str())
    }
}

/// Name, CPU ticks and resident pages of a `/proc/<pid>/stat` line.
pub fn parse_stat(line: &str) -> Option<(String, u64, u64)> {
    let (head, rest) = line.rsplit_once(')')?;
    let name = head.split_once('(')?.1;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    Some((program(name), ticks, fields.get(21)?.parse().ok()?))
}

fn snapshot() -> HashMap<u32, (String, u64, u64)> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return HashMap::new();
    };
    dir.filter_map(|entry| {
        let pid: u32 = entry.ok()?.file_name().to_str()?.parse().ok()?;
        let line = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        Some((pid, parse_stat(&line)?))
    })
    .collect()
}

/// The six programs holding the most memory. Blocks for half a second.
fn processes() -> Vec<Proc> {
    let before = snapshot();
    std::thread::sleep(Duration::from_millis(500));
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut found: HashMap<String, Proc> = HashMap::new();
    for (pid, (name, ticks, pages)) in snapshot() {
        let spent = before.get(&pid).map_or(0, |b| ticks.saturating_sub(b.1));
        let entry = found.entry(name.clone()).or_insert_with(|| Proc {
            name,
            ..Proc::default()
        });
        entry.pids.push(pid);
        entry.rss_kib += pages * 4;
        // 100 ticks a second, over half a second.
        entry.cpu += spent as f32 * 2.0 / cores as f32;
    }
    let mut list: Vec<Proc> = found.into_values().collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.rss_kib));
    list.truncate(6);
    list
}

pub fn parse_gpu(line: &str) -> Option<Gpu> {
    // Some drivers print fractions.
    let mut fields = line.trim().split(", ").map(|f| f.parse::<f32>().ok());
    let mut next = || fields.next().flatten();
    Some(Gpu {
        load: next()? as u8,
        used_mib: next()? as u32,
        total_mib: next()? as u32,
        temp: next()? as u8,
    })
}

pub fn load() -> SystemInfo {
    let gpu = output(
        "nvidia-smi",
        &[
            "--query-gpu=utilization.gpu,memory.used,memory.total,temperature.gpu",
            "--format=csv,noheader,nounits",
        ],
    );
    let df = output("df", &["-B1", "--output=target,used,size", "/", "/storage"]);
    let disks = df
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some(Disk {
                mount: fields.next()?.to_owned(),
                used: fields.next()?.parse().ok()?,
                total: fields.next()?.parse().ok()?,
            })
        })
        .collect();
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let uptime = read("/proc/uptime");
    let seconds: f64 = uptime
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();
    let memory = read("/proc/meminfo");
    SystemInfo {
        gpu: gpu.and_then(|s| parse_gpu(&s)),
        disks,
        uptime_minutes: seconds as u64 / 60,
        kernel: read("/proc/sys/kernel/osrelease").trim().to_owned(),
        top: processes(),
        memory_total_kib: (super::stats::parse_memory(&memory).1 * 1_048_576.0) as u64,
    }
}
