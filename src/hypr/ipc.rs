use std::env;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde::de::DeserializeOwned;

use super::State;

pub struct Hypr {
    dir: PathBuf,
}

impl Hypr {
    pub fn from_env() -> io::Result<Self> {
        let var = |name| env::var(name).map_err(|e| io::Error::other(format!("{name}: {e}")));
        let dir = PathBuf::from(var("XDG_RUNTIME_DIR")?)
            .join("hypr")
            .join(var("HYPRLAND_INSTANCE_SIGNATURE")?);
        Ok(Self { dir })
    }

    fn request(&self, command: &str) -> io::Result<String> {
        let mut socket = UnixStream::connect(self.dir.join(".socket.sock"))?;
        // A stuck compositor must not freeze the bar with it.
        let limit = Some(Duration::from_millis(500));
        socket.set_read_timeout(limit)?;
        socket.set_write_timeout(limit)?;
        socket.write_all(command.as_bytes())?;
        let mut reply = String::new();
        socket.read_to_string(&mut reply)?;
        Ok(reply)
    }

    fn query<T: DeserializeOwned>(&self, command: &str) -> io::Result<T> {
        serde_json::from_str(&self.request(command)?).map_err(io::Error::from)
    }

    pub fn state(&self) -> io::Result<State> {
        Ok(State {
            workspaces: self.query("j/workspaces")?,
            monitors: self.query("j/monitors")?,
        })
    }

    /// Hyprland runs a Lua config here, so dispatchers are Lua expressions.
    pub fn focus_workspace(&self, id: i64) -> io::Result<()> {
        let reply = self.request(&format!("dispatch hl.dsp.focus({{ workspace = {id} }})"))?;
        if reply.trim() == "ok" {
            Ok(())
        } else {
            Err(io::Error::other(reply))
        }
    }

    pub fn events(&self) -> io::Result<UnixStream> {
        let socket = UnixStream::connect(self.dir.join(".socket2.sock"))?;
        socket.set_nonblocking(true)?;
        Ok(socket)
    }
}

/// Whether a chunk of the event stream may change what the bar shows.
pub fn is_workspace_event(chunk: &str) -> bool {
    const PREFIXES: [&str; 8] = [
        "workspace",
        "createworkspace",
        "destroyworkspace",
        "moveworkspace",
        "focusedmon",
        "openwindow",
        "closewindow",
        "movewindow",
    ];
    chunk
        .lines()
        .any(|line| PREFIXES.iter().any(|p| line.starts_with(p)))
}
