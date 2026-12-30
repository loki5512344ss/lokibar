use std::{fs, process::Command};

use super::battery::{Charge, Mouse};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stats {
    pub cpu: u8,
    pub ram_used_gib: f32,
    pub ram_total_gib: f32,
    pub temp: Option<u8>,
    /// Volume in percent and whether the sink is muted.
    pub volume: Option<(u8, bool)>,
    pub mouse: Option<Charge>,
    /// Interfaces that hold a default route.
    pub uplinks: Vec<String>,
}

/// Keeps the previous CPU counters to turn totals into a load figure.
#[derive(Default)]
pub struct Sampler {
    idle: u64,
    total: u64,
    mouse: Mouse,
}

impl Sampler {
    pub fn sample(&mut self) -> Stats {
        let read = |path: &str| fs::read_to_string(path).unwrap_or_default();
        let (idle, total) = parse_cpu(&read("/proc/stat"));
        let spent = total.saturating_sub(self.total);
        let busy = spent.saturating_sub(idle.saturating_sub(self.idle));
        let cpu = (busy * 100).checked_div(spent).unwrap_or(0) as u8;
        (self.idle, self.total) = (idle, total);
        let (ram_used_gib, ram_total_gib) = parse_memory(&read("/proc/meminfo"));
        Stats {
            cpu,
            ram_used_gib,
            ram_total_gib,
            temp: cpu_temperature(),
            volume: volume(),
            mouse: self.mouse.poll(),
            uplinks: parse_routes(&read("/proc/net/route")),
        }
    }
}

/// Returns idle and total jiffies of the aggregate CPU line.
pub fn parse_cpu(stat: &str) -> (u64, u64) {
    let fields: Vec<u64> = stat
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .skip(1)
        .filter_map(|f| f.parse().ok())
        .collect();
    let idle = fields.iter().skip(3).take(2).sum();
    (idle, fields.iter().take(8).sum())
}

pub fn parse_memory(meminfo: &str) -> (f32, f32) {
    let field = |name: &str| {
        meminfo
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|v| v.split_whitespace().next())
            .and_then(|v| v.parse::<f32>().ok())
            .map_or(0.0, |kib| kib / 1_048_576.0)
    };
    let total = field("MemTotal:");
    (total - field("MemAvailable:"), total)
}

pub fn parse_routes(table: &str) -> Vec<String> {
    let mut list: Vec<String> = table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (iface, destination) = (fields.next()?, fields.next()?);
            (destination == "00000000").then(|| iface.to_owned())
        })
        .collect();
    list.dedup();
    list
}

pub fn parse_volume(reply: &str) -> Option<(u8, bool)> {
    let value: f32 = reply.split_whitespace().nth(1)?.parse().ok()?;
    Some(((value * 100.0).round() as u8, reply.contains("MUTED")))
}

pub fn volume() -> Option<(u8, bool)> {
    let out = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .ok()?;
    parse_volume(&String::from_utf8_lossy(&out.stdout))
}

fn cpu_temperature() -> Option<u8> {
    fs::read_dir("/sys/class/hwmon").ok()?.find_map(|entry| {
        let dir = entry.ok()?.path();
        let name = fs::read_to_string(dir.join("name")).ok()?;
        if !matches!(name.trim(), "coretemp" | "k10temp") {
            return None;
        }
        let raw = fs::read_to_string(dir.join("temp1_input")).ok()?;
        Some((raw.trim().parse::<u32>().ok()? / 1000) as u8)
    })
}

/// Samples once a second on its own thread, so a stuck `wpctl` cannot freeze
/// the bar. Stops when `send` returns false.
pub fn watch(mut send: impl FnMut(Stats) -> bool + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("lokibar-stats".into())
        .spawn(move || {
            let mut sampler = Sampler::default();
            while send(sampler.sample()) {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        })?;
    Ok(())
}
