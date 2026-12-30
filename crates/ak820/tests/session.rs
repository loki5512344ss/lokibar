//! Operation sequences, pauses and reply handling, captured with the recorder.
//! Expected orders follow gha-projects/ak820-mac (`enviar`, `subir_tabla`,
//! `subir_macros`, `enviar_ajustes`, `cmd_imagen`, `cuadro_en_vivo`).

use std::time::Duration;

use ak820::screen::{Frame, encode, test_pattern};
use ak820::transport::{Event, SCREEN_BLOCK_LEN};
use ak820::{
    ClockTime, Error, KeyAction, Keyboard, Keymap, Layer, Lighting, Macro, MacroMode, Mods,
    Recorder, Rgb, SystemSettings,
};

/// Compact trace: `S35` sleep, `F04-18-00` feature (bytes 0, 1, 8), `D` data packet,
/// `G` reply read, `W` screen block, `R` screen read.
fn trace(rec: &Recorder) -> Vec<String> {
    rec.events
        .iter()
        .map(|e| match e {
            Event::Sleep(d) => format!("S{}", d.as_millis()),
            Event::SetFeature(p) if p[0] == 4 => format!("F{:02X}-{:02X}-{:02X}", p[0], p[1], p[8]),
            Event::SetFeature(_) => "D".into(),
            Event::GetFeature(_) => "G".into(),
            Event::ScreenWrite(_) => "W".into(),
            Event::ScreenRead(..) => "R".into(),
        })
        .collect()
}

fn keyboard() -> Keyboard<Recorder> {
    Keyboard::new(Recorder::new())
}

const T: ClockTime = ClockTime {
    year: 2026,
    month: 12,
    day: 30,
    hour: 21,
    minute: 5,
    second: 0,
    weekday: 3,
};

#[test]
fn clock_sequence() {
    let mut kb = keyboard();
    kb.sync_clock(&T).unwrap();
    let rec = kb.into_transport();
    let expected = [
        "S35",
        "F04-18-01",
        "S35",
        "G",
        "S35",
        "F04-28-01",
        "S35",
        "G",
        "S35",
        "D",
        "S35",
        "G",
        "S35",
        "F04-02-00",
        "S35",
        "G",
        "S100",
    ];
    assert_eq!(trace(&rec), expected);
    assert_eq!(rec.features()[2], ak820::proto::clock_packet(&T).unwrap());
}

#[test]
fn lighting_sequence_commits_then_saves() {
    let mut kb = keyboard();
    kb.set_lighting(&Lighting::default()).unwrap();
    let features: Vec<String> = trace(kb.transport())
        .into_iter()
        .filter(|s| s.starts_with('F') || s == "D")
        .collect();
    assert_eq!(
        features,
        ["F04-18-00", "F04-13-01", "D", "F04-02-00", "F04-F0-00"]
    );
    let data = kb.transport().features()[2];
    assert_eq!(data[..12], [0x0B, 255, 255, 255, 0, 0, 0, 0, 1, 5, 3, 0]);
}

#[test]
fn screen_sequence_matches_gha() {
    let mut kb = keyboard();
    let frames = [Frame::from_rgb(&test_pattern(), 0).unwrap()];
    let mut seen = Vec::new();
    let report = kb
        .upload_screen(&frames, |done, total| seen.push((done, total)))
        .unwrap();
    assert_eq!(report.blocks, 9);
    assert!(report.odd_acks.is_empty());
    assert_eq!(seen.last(), Some(&(9, 9)));
    let rec = kb.into_transport();
    let mut expected = vec![
        "R",
        "S35",
        "F04-18-00",
        "S35",
        "G",
        "S35",
        "F04-72-09",
        "S35",
        "G",
    ];
    for _ in 0..9 {
        expected.extend(["W", "R"]);
    }
    expected.extend(["S35", "F04-02-00", "S35", "G", "S100"]);
    assert_eq!(trace(&rec), expected);
    // 04 72: slot 1 in byte 2, block count little-endian in bytes 8..10.
    assert_eq!(rec.features()[1][..10], [4, 0x72, 1, 0, 0, 0, 0, 0, 9, 0]);
    assert_eq!(rec.screen_payload(), encode(&frames).unwrap());
    let reads: Vec<Duration> = rec
        .events
        .iter()
        .filter_map(|e| match e {
            Event::ScreenRead(t, Some(_)) => Some(*t),
            _ => None,
        })
        .collect();
    assert_eq!(reads, vec![Duration::from_millis(1000); 9]);
}

#[test]
fn big_animation_uses_two_byte_block_count() {
    let mut kb = keyboard();
    let frame = Frame::from_rgb(&test_pattern(), 40).unwrap();
    kb.upload_screen(&vec![frame; 140], |_, _| {}).unwrap();
    let rec = kb.into_transport();
    assert_eq!(rec.features()[1][8..10], 1121u16.to_le_bytes());
    assert_eq!(rec.screen_blocks().len(), 1121);
    assert!(
        rec.screen_blocks()
            .iter()
            .all(|b| b.len() == SCREEN_BLOCK_LEN)
    );
}

#[test]
fn missing_ack_stops_without_commit() {
    let mut rec = Recorder::new();
    rec.ack_limit = Some(3);
    let mut kb = Keyboard::new(rec);
    let frames = [Frame::from_rgb(&test_pattern(), 0).unwrap()];
    let err = kb.upload_screen(&frames, |_, _| {}).unwrap_err();
    assert!(matches!(err, Error::NoAck { block: 4, total: 9 }), "{err}");
    let rec = kb.into_transport();
    assert_eq!(rec.screen_blocks().len(), 4);
    assert!(rec.features().iter().all(|p| p[1] != 0x02), "no commit");
}

#[test]
fn key_tables_and_macros() {
    let mut km = Keymap::default();
    let hello = km.add_macro(Macro::text("hello").unwrap()).unwrap();
    km.set(
        Layer::Normal,
        121,
        KeyAction::Macro {
            index: hello,
            mode: MacroMode::Once,
            count: 1,
        },
    )
    .unwrap();
    km.set(
        Layer::Fn,
        121,
        KeyAction::Key {
            mods: Mods::CTRL,
            usage: 0x06,
        },
    )
    .unwrap();
    let mut kb = keyboard();
    kb.set_keymap(&km).unwrap();
    let rec = kb.into_transport();
    let t = trace(&rec);
    let commands: Vec<&String> = t.iter().filter(|s| s.starts_with('F')).collect();
    let expected = [
        "F04-19-00",
        "F04-15-09",
        "F04-02-00", // macros: no 04 18
        "F04-18-00",
        "F04-11-09",
        "F04-02-00",
        "F04-F0-00", // normal layer
        "F04-18-00",
        "F04-27-09",
        "F04-02-00",
        "F04-F0-00", // Fn layer
    ];
    assert_eq!(commands, expected);
    // Table data goes without reads, 35 ms after each packet (gha subir_tabla).
    let start = t.iter().position(|s| s == "F04-11-09").unwrap() + 3;
    assert_eq!(t[start..start + 4], ["D", "S35", "D", "S35"]);
    assert_eq!(
        t.iter().filter(|s| *s == "D").count(),
        9 + 9 + 9,
        "\"hello\": 488 bytes -> 9 packets"
    );
    let fn_table = km.table(Layer::Fn).unwrap();
    let sent: Vec<u8> = rec.features()[rec.features().len() - 11..][..9].concat();
    assert_eq!(sent, fn_table);
}

#[test]
fn reset_keys_sends_empty_tables() {
    let mut kb = keyboard();
    kb.reset_keys().unwrap();
    let rec = kb.into_transport();
    let data: Vec<[u8; 64]> = rec.features().into_iter().filter(|p| p[0] != 4).collect();
    assert_eq!(data.len(), 8 + 9 + 9);
    let empty = ak820::proto::key_table([]);
    assert_eq!(data[8..17].concat(), empty);
    assert_eq!(data[17..].concat(), empty);
}

#[test]
fn bad_checksum_is_retried_then_reported() {
    let mut rec = Recorder::new();
    rec.bad_commits = 1;
    let mut kb = Keyboard::new(rec);
    kb.set_system(&SystemSettings::default()).unwrap();
    let rec = kb.into_transport();
    assert_eq!(
        rec.features()
            .iter()
            .filter(|p| p[..2] == [4, 0x17])
            .count(),
        2
    );

    let mut rec = Recorder::new();
    rec.bad_commits = 3;
    let mut kb = Keyboard::new(rec);
    let err = kb.reset_keys().unwrap_err();
    assert!(
        matches!(err, Error::Checksum { command: 0x15, .. }),
        "{err}"
    );
    // With checks off the sums are ignored, as gha does for images.
    let mut rec = Recorder::new();
    rec.bad_commits = 3;
    let mut kb = Keyboard::new(rec).with_reply_checks(false);
    kb.reset_keys().unwrap();
}

#[test]
fn busy_begin_is_retried() {
    let mut rec = Recorder::new();
    let mut busy = [0u8; 64];
    busy[..4].copy_from_slice(&[4, 0x18, 0, 0xFF]);
    rec.scripted.extend([[0u8; 64], busy]);
    let mut kb = Keyboard::new(rec);
    kb.sync_clock(&T).unwrap();
    let rec = kb.into_transport();
    assert_eq!(
        rec.features()
            .iter()
            .filter(|p| p[..2] == [4, 0x18])
            .count(),
        3
    );
    assert_eq!(
        rec.events
            .iter()
            .filter(|e| **e == Event::Sleep(Duration::from_millis(300)))
            .count(),
        2
    );
}

#[test]
fn refused_command_stops_before_data() {
    let mut rec = Recorder::new();
    let mut ok = [0u8; 64];
    ok[..4].copy_from_slice(&[4, 0x18, 0, 1]);
    let mut refused = [0u8; 64];
    refused[..4].copy_from_slice(&[4, 0x28, 0, 2]);
    rec.scripted.extend([ok, refused]);
    let mut kb = Keyboard::new(rec);
    let err = kb.sync_clock(&T).unwrap_err();
    assert!(matches!(err, Error::Refused { command: 0x28, .. }), "{err}");
    assert_eq!(kb.transport().features().len(), 2);
}

#[test]
fn settings_and_per_key_and_live() {
    let mut kb = keyboard();
    kb.set_system(&SystemSettings::default()).unwrap();
    let t = trace(kb.transport());
    let i = t.iter().position(|s| s == "F04-17-01").unwrap();
    assert_eq!(
        t[i..i + 7],
        ["F04-17-01", "S35", "G", "S35", "D", "S35", "S35"]
    );
    assert_eq!(kb.transport().features()[1][2], 1, "04 17 01");

    let mut kb = keyboard();
    kb.set_key_colors(&[(1, Rgb::new(255, 0, 0))], 4).unwrap();
    let f = kb.transport().features();
    assert_eq!(f[2][0], 0x80);
    assert_eq!(f[2][9], 4);
    assert_eq!(f[5][..2], [4, 0x18]);
    assert_eq!(f[6][..2], [4, 0x23]);
    assert_eq!(f[7][4..8], [1, 255, 0, 0]);

    let mut kb = keyboard();
    kb.live_colors(&[(1, Rgb::new(9, 8, 7))]).unwrap();
    let t = trace(kb.transport());
    let mut expected = vec!["F04-20-08", "S5"];
    for _ in 0..8 {
        expected.extend(["D", "S2"]);
    }
    expected.extend(["F04-02-00", "S5", "G"]);
    assert_eq!(t, expected);
}
