mod wayland;

use std::io::Write;
use std::os::unix::net::UnixStream;

use lokibar::sys::socket_path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Not `args`: it panics on bytes that are not UTF-8.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => wayland::run(),
        ["toggle", panel] => {
            let mut socket = UnixStream::connect(socket_path()?)?;
            socket.write_all(panel.as_bytes())?;
            Ok(())
        }
        _ => Err("usage: lokibar [toggle launcher|control|day|media|network|system|clipboard|wallpapers|keys|emoji|keyboard|osd]".into()),
    }
}
