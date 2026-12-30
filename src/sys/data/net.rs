//! Which programs are online and which way their traffic leaves.

use std::collections::BTreeMap;

use super::output;
use crate::sys::spawn;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Direct,
    Wired,
    Usb,
    Vpn,
}

impl Route {
    pub const ALL: [Self; 4] = [Self::Direct, Self::Wired, Self::Usb, Self::Vpn];

    /// Name `lokibar-net` knows it by.
    pub fn id(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Wired => "wired",
            Self::Usb => "usb",
            Self::Vpn => "vpn",
        }
    }

    pub fn of_cgroup(cgroup: &str) -> Self {
        Self::ALL[1..]
            .iter()
            .copied()
            .find(|r| cgroup.contains(&format!("/lk-{}.slice/", r.id())))
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetApp {
    pub name: String,
    pub pids: Vec<u32>,
    pub connections: u32,
    pub route: Route,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetState {
    pub apps: Vec<NetApp>,
    /// Interfaces that hold a default route.
    pub uplinks: Vec<String>,
    /// VPN backend in use; empty when routing rules are not installed.
    pub backend: String,
    pub warp: bool,
    /// Whether Throne listens on its proxy port.
    pub throne: bool,
}

/// Program name and pid of one `ss -tunpH` line, unless it stays on this host.
pub fn parse_socket(line: &str) -> Option<(String, u32)> {
    let peer = line.split_whitespace().nth(5)?;
    if peer.starts_with("127.") || peer.starts_with("[::1]") {
        return None;
    }
    let users = line.split_once("users:((\"")?.1;
    let (name, rest) = users.split_once('"')?;
    let pid = rest.split_once("pid=")?.1.split(',').next()?;
    Some((program(name), pid.parse().ok()?))
}

/// Strips the Nix wrapper dressing from a process name, which the kernel may
/// have cut at 15 characters.
pub fn program(comm: &str) -> String {
    // Firefox names its helper processes after their job.
    const FIREFOX: [&str; 7] = [
        "Isolated Web Co",
        "Web Content",
        "WebExtensions",
        "Privileged Cont",
        "RDD Process",
        "Utility Process",
        "Socket Process",
    ];
    if FIREFOX.contains(&comm) {
        return "firefox".to_owned();
    }
    let bare = comm.strip_prefix('.').unwrap_or(comm);
    match bare.find("-wra") {
        Some(at) if comm.starts_with('.') => bare[..at].to_owned(),
        _ => bare.to_owned(),
    }
}

fn apps(sockets: &str) -> Vec<NetApp> {
    let mut found: BTreeMap<String, NetApp> = BTreeMap::new();
    for (name, pid) in sockets.lines().filter_map(parse_socket) {
        let app = found.entry(name.clone()).or_insert_with(|| NetApp {
            name,
            pids: Vec::new(),
            connections: 0,
            route: Route::Direct,
        });
        app.connections += 1;
        if !app.pids.contains(&pid) {
            let cgroup = std::fs::read_to_string(format!("/proc/{pid}/cgroup"));
            app.route = Route::of_cgroup(&cgroup.unwrap_or_default());
            app.pids.push(pid);
        }
    }
    let mut list: Vec<NetApp> = found.into_values().collect();
    list.sort_by_key(|a| std::cmp::Reverse(a.connections));
    list
}

pub fn load() -> NetState {
    let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let proxies = "http://127.0.0.1:9097/proxies/vpn";
    let backend = output("curl", &["-fsS", "-m", "1", proxies])
        .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
        .and_then(|v| v["now"].as_str().map(str::to_owned));
    let status = output("warp-cli", &["--accept-tos", "status"]).unwrap_or_default();
    let listening = output("ss", &["-ltnH", "sport = :2080"]).unwrap_or_default();
    NetState {
        apps: apps(&output("ss", &["-tunpH"]).unwrap_or_default()),
        uplinks: crate::sys::stats::parse_routes(&routes),
        backend: backend.unwrap_or_default(),
        warp: status.contains("Status update: Connected"),
        throne: !listening.trim().is_empty(),
    }
}

/// Moves every process of a program; new connections take the new path.
pub fn move_app(app: &NetApp, route: Route) {
    for pid in &app.pids {
        output("lokibar-net", &["move", route.id(), &pid.to_string()]);
    }
}

pub fn set_backend(name: &str) {
    output("lokibar-net", &["backend", name]);
}

pub fn set_warp(on: bool) {
    let verb = if on { "connect" } else { "disconnect" };
    output("warp-cli", &["--accept-tos", verb]);
}

pub fn open_throne() {
    spawn("uwsm", &["app", "--", "throne"]);
}
