//! Volume of the single programs that are playing sound.

use serde_json::Value;

use super::data::net::program;
use super::data::output;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub name: String,
    /// PipeWire nodes of that program.
    pub ids: Vec<u32>,
    pub volume: u8,
    pub muted: bool,
}

/// Playback streams of a `pw-dump`, one entry per program.
pub fn parse(dump: &str) -> Vec<Stream> {
    let objects: Vec<Value> = serde_json::from_str(dump).unwrap_or_default();
    let mut list: Vec<Stream> = Vec::new();
    for object in &objects {
        let info = &object["info"];
        let props = &info["props"];
        if props["media.class"].as_str() != Some("Stream/Output/Audio") {
            continue;
        }
        let Some(id) = object["id"].as_u64().and_then(|id| u32::try_from(id).ok()) else {
            continue;
        };
        let text = |key: &str| props[key].as_str().unwrap_or_default();
        let app = text("application.name");
        // Chromium-based programs hide behind the name of their voice library.
        let name = if app.is_empty() || app.starts_with("WEBRTC") {
            let binary = program(text("application.process.binary"));
            if binary.is_empty() {
                // Node names carry a unique tail after the first dot.
                text("node.name")
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            } else {
                binary
            }
        } else {
            app.to_owned()
        };
        let Some(state) = info["params"]["Props"]
            .as_array()
            .and_then(|all| all.iter().find(|p| p["channelVolumes"].is_array()))
        else {
            continue;
        };
        // PipeWire keeps linear gain; sliders are cubic.
        let gain = state["channelVolumes"][0].as_f64().unwrap_or_default();
        let volume = (gain.cbrt() * 100.0).round().clamp(0.0, 150.0) as u8;
        let muted = state["mute"].as_bool().unwrap_or_default();
        match list.iter_mut().find(|s| s.name == name) {
            Some(stream) => stream.ids.push(id),
            None => list.push(Stream {
                name,
                ids: vec![id],
                volume,
                muted,
            }),
        }
    }
    list
}

pub fn load() -> Vec<Stream> {
    parse(&output("pw-dump", &[]).unwrap_or_default())
}
