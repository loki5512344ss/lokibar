mod ipc;

pub use ipc::{Hypr, is_workspace_event};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Workspace {
    /// Absent for special workspaces.
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub monitor: String,
    pub windows: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActiveWorkspace {
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    #[serde(default)]
    pub focused: bool,
    pub name: String,
    pub active_workspace: ActiveWorkspace,
}

#[derive(Debug, Default)]
pub struct State {
    pub workspaces: Vec<Workspace>,
    pub monitors: Vec<Monitor>,
}

impl State {
    /// Regular workspaces of one monitor, ordered by id.
    pub fn on_monitor<'a>(&'a self, monitor: &'a str) -> Vec<&'a Workspace> {
        let mut list: Vec<_> = self
            .workspaces
            .iter()
            .filter(|w| w.id > 0 && w.monitor == monitor)
            .collect();
        list.sort_by_key(|w| w.id);
        list
    }

    pub fn active_on(&self, monitor: &str) -> Option<i64> {
        self.monitors
            .iter()
            .find(|m| m.name == monitor)
            .map(|m| m.active_workspace.id)
    }
}
