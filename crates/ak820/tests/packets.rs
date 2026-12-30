//! Packet bytes against the reference implementations.
//!
//! "gha" = gha-projects/ak820-mac `ak820.py` (hardware-verified on 0c45:800A),
//! "dark" = DarkTiengo/ak820ctl `proto.rs` (USB captures of the official driver),
//! "wsclx" = wsclx/ak820pro-modder `legacy.rs` (hardware-verified on 0c45:800A).

use ak820::proto::{
    ClockTime, Direction, Effect, KeyAction, Keymap, Layer, Lighting, Macro, MacroMode, Mods,
    MouseButtons, Rgb, SystemSettings, checksum, clock_packet, color_table, control,
    custom_lighting_packet, key_table, live_frame, macro_block,
};

#[test]
fn control_packet_layout() {
    // gha paquete_control(0x11, byte8=9) and dark wired_cmd(0x13, 1).
    let p = control(0x11, 0, 9);
    assert_eq!(p[..10], [0x04, 0x11, 0, 0, 0, 0, 0, 0, 9, 0]);
    assert!(p[10..].iter().all(|&b| b == 0));
    assert_eq!(
        control(0x72, 1, 0x0461)[..10],
        [4, 0x72, 1, 0, 0, 0, 0, 0, 0x61, 0x04]
    );
}

#[test]
fn clock_matches_gha_and_dark_capture() {
    // 2026-10-22 08:09:32 is a Thursday: gha's fixed 04 and the captured weekday agree.
    let t = ClockTime {
        year: 2026,
        month: 10,
        day: 22,
        hour: 8,
        minute: 9,
        second: 32,
        weekday: 4,
    };
    let p = clock_packet(&t).unwrap();
    assert_eq!(
        p[..11],
        [
            0x00, 0x01, 0x5A, 0x1A, 0x0A, 0x16, 0x08, 0x09, 0x20, 0x00, 0x04
        ]
    );
    assert!(p[11..62].iter().all(|&b| b == 0));
    assert_eq!(p[62..], [0xAA, 0x55]);
    let sunday = ClockTime { weekday: 0, ..t };
    assert_eq!(clock_packet(&sunday).unwrap()[10], 0);
    assert!(clock_packet(&ClockTime { month: 13, ..t }).is_err());
}

#[test]
fn lighting_matches_dark_capture() {
    // dark: "static blue, brightness 5, speed 3" captured from the official driver.
    let l = Lighting {
        effect: Effect::Static,
        color: Rgb::new(0, 0, 0xFF),
        rainbow: false,
        brightness: 5,
        speed: 3,
        direction: Direction::Left,
    };
    let p = l.packet().unwrap();
    assert_eq!(
        p[..16],
        [1, 0, 0, 0xFF, 0, 0, 0, 0, 0, 5, 3, 0, 0, 0, 0xAA, 0x55]
    );
    assert!(p[16..].iter().all(|&b| b == 0));
}

#[test]
fn lighting_fields_match_gha_offsets() {
    // gha paquete_luces: [0]=effect [1..4]=RGB [8]=rainbow [9]=brightness [10]=speed [11]=dir.
    let l = Lighting {
        effect: Effect::Breath,
        color: Rgb::new(0x12, 0x34, 0x56),
        rainbow: true,
        brightness: 3,
        speed: 0,
        direction: Direction::Up,
    };
    let p = l.packet().unwrap();
    assert_eq!(p[..12], [7, 0x12, 0x34, 0x56, 0, 0, 0, 0, 1, 3, 0, 2]);
    assert!(Lighting { brightness: 6, ..l }.packet().is_err());
    // Off carries only the effect byte and the trailer (dark).
    let off = Lighting {
        effect: Effect::Off,
        ..l
    }
    .packet()
    .unwrap();
    assert_eq!(
        off[..16],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xAA, 0x55]
    );
}

#[test]
fn custom_effect_packet_matches_dark_and_wsclx() {
    let p = custom_lighting_packet(4).unwrap();
    assert_eq!(p[0], 0x80);
    assert_eq!(p[9], 4);
    assert_eq!(p[14..16], [0xAA, 0x55]);
    assert_eq!(p.iter().filter(|&&b| b != 0).count(), 4);
}

#[test]
fn effects_are_the_official_twenty() {
    assert_eq!(Effect::ALL.len(), 20);
    for (code, e) in Effect::ALL.iter().enumerate() {
        assert_eq!(usize::from(e.code()), code);
        assert_eq!(Effect::from_code(e.code()), Some(*e));
        assert_eq!(Effect::parse(e.id()), Some(*e));
        assert!(!e.name_ru().is_empty());
    }
    assert_eq!(Effect::parse("Волна"), Some(Effect::Rolling));
    assert_eq!(Effect::parse("11"), Some(Effect::Rolling));
    assert_eq!(Effect::from_code(20), None);
    let names = ak820::effect_names_ru();
    assert_eq!(names[0], "Выключено");
    assert_eq!(names[19], "Челнок");
    assert!(Effect::Scrolling.caps().vertical && !Effect::Scrolling.caps().horizontal);
    assert!(Effect::Rolling.caps().horizontal);
    assert!(!Effect::Spectrum.caps().color);
}

#[test]
fn settings_match_gha_defaults() {
    let p = SystemSettings::default().packet().unwrap();
    assert_eq!(p[..9], [0, 1, 0, 0, 0, 0, 2, 0, 2]);
    assert_eq!(p[62..], [0xAA, 0x55]);
    let custom = SystemSettings {
        block_win: true,
        block_alt_tab: true,
        fn_mode: ak820::FnMode::Toggle,
        sleep: ak820::SleepTimer::Never,
        response: 5,
        ..SystemSettings::default()
    };
    assert_eq!(custom.packet().unwrap()[..9], [0, 1, 1, 0, 1, 1, 0, 0, 5]);
    assert!(
        SystemSettings {
            response: 0,
            ..custom
        }
        .packet()
        .is_err()
    );
}

#[test]
fn key_table_matches_gha_pgdn_to_b() {
    // gha tabla_teclas({121: entrada_tecla("b")}).
    let mut km = Keymap::default();
    km.set(
        Layer::Normal,
        121,
        KeyAction::Key {
            mods: Mods::NONE,
            usage: 0x05,
        },
    )
    .unwrap();
    let t = km.table(Layer::Normal).unwrap();
    assert_eq!(t.len(), 576);
    assert_eq!(t[484..488], [0x02, 0x00, 0x05, 0x00]);
    assert_eq!(t[574..], [0xAA, 0x55]);
    assert_eq!(t.iter().filter(|&&b| b != 0).count(), 4);
    assert_eq!(km.table(Layer::Fn).unwrap(), key_table([]));
}

#[test]
fn key_action_slots_match_gha() {
    let combo = KeyAction::Key {
        mods: Mods::GUI | Mods::SHIFT,
        usage: 0x04,
    };
    assert_eq!(combo.bytes(), [0x02, 0x0A, 0x04, 0]);
    assert_eq!(KeyAction::Media(0xE9).bytes(), [0x03, 0xE9, 0, 0]);
    assert_eq!(KeyAction::Media(0x0192).bytes(), [0x03, 0x92, 0x01, 0]);
    assert_eq!(
        KeyAction::Mouse(MouseButtons::RIGHT).bytes(),
        [0x01, 0x01, 0x02, 0]
    );
    assert_eq!(KeyAction::WheelUp.bytes(), [0x01, 0x03, 0x01, 0]);
    assert_eq!(KeyAction::WheelDown.bytes(), [0x01, 0x03, 0xFF, 0]);
    assert_eq!(
        KeyAction::MultiKey([0x04, 0x16, 0]).bytes(),
        [0x07, 0x04, 0x16, 0]
    );
    let m = KeyAction::Macro {
        index: 2,
        mode: MacroMode::Times,
        count: 3,
    };
    assert_eq!(m.bytes(), [0x06, 2, 1, 3]);
    assert_eq!(KeyAction::Disabled.bytes(), [0x05, 0x03, 0, 0]);
    assert_eq!(KeyAction::Default.bytes(), [0; 4]);
}

#[test]
fn keymap_rejects_forbidden_keys() {
    let mut km = Keymap::default();
    let b = KeyAction::Key {
        mods: Mods::NONE,
        usage: 0x05,
    };
    assert!(km.set(Layer::Normal, 96, b).is_err(), "Fn");
    assert!(km.set(Layer::Normal, 200, b).is_err(), "no such key");
    for fixed in [1, 103, 117, 67, 92, 119] {
        assert!(km.set(Layer::Fn, fixed, b).is_err(), "fn layer {fixed}");
        assert!(km.set(Layer::Normal, fixed, b).is_ok());
    }
    km.set(Layer::Fn, 121, KeyAction::Media(0xCD)).unwrap();
    km.set(Layer::Fn, 121, KeyAction::Default).unwrap();
    assert!(km.layer(Layer::Fn).is_empty());
    let dangling = KeyAction::Macro {
        index: 0,
        mode: MacroMode::Once,
        count: 1,
    };
    km.set(Layer::Normal, 121, dangling).unwrap();
    assert!(
        km.table(Layer::Normal).is_err(),
        "macro 0 does not exist yet"
    );
}

#[test]
fn macro_block_matches_gha_text_macro() {
    // gha: teclas avpag=texto:hi -> bloque_macros([eventos_texto("hi")]).
    let mut km = Keymap::default();
    let index = km.add_macro(Macro::text("hi").unwrap()).unwrap();
    let block = macro_block(km.macros()).unwrap();
    assert_eq!(block.len(), 512);
    assert_eq!(block[..4], [0x90, 0x01, 0, 0]);
    assert_eq!(block[400..408], [8, 0, 0, 0, 0, 0, 0, 0]);
    #[rustfmt::skip]
    let events = [
        0, 0, 0x0B, 0xB0, 0x0F, 0, 0, 0x50, 0, 0, 0x0B, 0x30, 0x0F, 0, 0, 0x50,
        0, 0, 0x0C, 0xB0, 0x0F, 0, 0, 0x50, 0, 0, 0x0C, 0x30, 0x0F, 0, 0, 0x50,
    ];
    assert_eq!(block[408..440], events);
    assert!(block[440..510].iter().all(|&b| b == 0));
    assert_eq!(block[510..], [0xAA, 0x55]);
    let play = KeyAction::Macro {
        index,
        mode: MacroMode::Once,
        count: 1,
    };
    assert_eq!(play.bytes(), [0x06, 0, 0, 1]);
}

#[test]
fn macro_block_padding_and_shift() {
    // Empty block (factory reset): 400 bytes used -> 8 packets.
    let empty = macro_block(&[]).unwrap();
    assert_eq!(empty.len(), 512);
    assert_eq!(checksum(&empty), 0xAA + 0x55);
    // "A" presses Shift first and releases it last.
    let a = Macro::text("A").unwrap();
    let bytes: Vec<[u8; 4]> = a.events.iter().map(|e| e.bytes()).collect();
    assert_eq!(bytes[0], [0, 0, 0xE1, 0xB0]);
    assert_eq!(bytes[2], [0, 0, 0x04, 0xB0]);
    assert_eq!(bytes[4], [0, 0, 0x04, 0x30]);
    assert_eq!(bytes[6], [0, 0, 0xE1, 0x30]);
    assert_eq!(
        Macro::text("!").unwrap().events[2].bytes(),
        [0, 0, 0x1E, 0xB0]
    );
    assert!(Macro::text("ж").is_err());
    let double = Macro::double_click();
    assert_eq!(double.events[0].bytes(), [0, 0, 1, 0x90]);
    assert_eq!(double.events[2].bytes(), [0, 0, 1, 0x10]);
    // A block that no longer fits in 3584 bytes is refused.
    let long = Macro::new(vec![ak820::MacroEvent::Delay(10); 800]);
    assert!(macro_block(&[long]).is_err());
}

#[test]
fn color_table_matches_dark() {
    // dark keys_packet([(1, [255,0,0]), (121, [0,0,255])]).
    let t = color_table([(1, Rgb::new(255, 0, 0)), (121, Rgb::new(0, 0, 255))]);
    assert_eq!(t[4..8], [1, 255, 0, 0]);
    assert_eq!(t[484..488], [121, 0, 0, 255]);
    assert_eq!(t[574..], [0xAA, 0x55]);
}

#[test]
fn live_frame_is_sequential() {
    // gha cuadro_en_vivo: entries one after another, not by slot.
    let f = live_frame(&[(121, Rgb::new(1, 2, 3)), (1, Rgb::new(4, 5, 6))]).unwrap();
    assert_eq!(f[..8], [121, 1, 2, 3, 1, 4, 5, 6]);
    assert!(f[8..].iter().all(|&b| b == 0));
    assert!(live_frame(&vec![(1, Rgb::default()); 129]).is_err());
}

#[test]
fn rgb_parsing() {
    assert_eq!(Rgb::parse_hex("#ff0080").unwrap(), Rgb::new(255, 0, 128));
    assert!(Rgb::parse_hex("ff00").is_err());
    assert!(Rgb::parse_hex("gg0000").is_err());
}
