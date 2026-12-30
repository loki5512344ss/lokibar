pub mod apps;
pub mod audio;
pub mod battery;
pub mod data;
pub mod kb;
pub mod stats;
pub mod system;
pub mod tools;

use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn socket_path() -> io::Result<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("lokibar.sock"))
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))
}

/// Starts a program detached from the bar and reaps it in the background.
pub fn spawn(program: &str, args: &[&str]) {
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(0)
        .spawn();
    match child {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("lokibar: {program}: {e}"),
    }
}
