//! Layout table against the official `rgb-keyboard.xml` and gha's `POSICION_TECLA`,
//! plus hidraw discovery helpers.

use std::collections::HashSet;
use std::path::PathBuf;

use ak820::layout::{self, FN_INDEX};
use ak820::transport::{
    CONFIG_DESCRIPTOR, Candidate, SCREEN_DESCRIPTOR, nodes_from, parse_usage_page,
};

#[test]
fn eighty_one_unique_keys() {
    let keys = layout::keys();
    assert_eq!(keys.len(), 81);
    let indices: HashSet<u8> = keys.iter().map(|k| k.index).collect();
    assert_eq!(indices.len(), 81);
    let ids: HashSet<&str> = keys.iter().map(|k| k.id).collect();
    assert_eq!(ids.len(), 81);
    assert!(keys.iter().all(|k| (1..=121).contains(&k.index)));
}

#[test]
fn indices_match_gha() {
    // gha POSICION_TECLA.
    let expected = [
        ("esc", 1),
        ("f1", 2),
        ("f12", 13),
        ("delete", 119),
        ("grave", 19),
        ("1", 20),
        ("0", 29),
        ("minus", 30),
        ("equal", 31),
        ("backspace", 103),
        ("home", 117),
        ("tab", 37),
        ("q", 38),
        ("p", 47),
        ("lbracket", 48),
        ("rbracket", 49),
        ("backslash", 67),
        ("pgup", 118),
        ("capslock", 55),
        ("a", 56),
        ("l", 64),
        ("semicolon", 65),
        ("quote", 66),
        ("enter", 85),
        ("pgdn", 121),
        ("lshift", 73),
        ("z", 74),
        ("m", 80),
        ("slash", 83),
        ("rshift", 84),
        ("up", 101),
        ("lctrl", 91),
        ("win", 92),
        ("lalt", 93),
        ("space", 94),
        ("ralt", 95),
        ("fn", 96),
        ("rctrl", 98),
        ("left", 99),
        ("down", 100),
        ("right", 102),
    ];
    for (id, index) in expected {
        assert_eq!(layout::find(id).map(|k| k.index), Some(index), "{id}");
    }
    assert_eq!(layout::find("PgDn").map(|k| k.index), Some(121), "by label");
    assert_eq!(layout::key(49).map(|k| k.label), Some("}]"));
}

#[test]
fn default_codes_and_fn_layer() {
    let code = |id| layout::find(id).map(|k| k.code);
    assert_eq!(code("a"), Some(0x04));
    assert_eq!(code("esc"), Some(0x29));
    assert_eq!(code("pgdn"), Some(0x4E));
    assert_eq!(code("rctrl"), Some(0xE4));
    let fixed: HashSet<u8> = layout::keys()
        .iter()
        .filter(|k| !k.fn_layer_allowed())
        .map(|k| k.index)
        .collect();
    assert_eq!(fixed, HashSet::from([1, 103, 117, 67, 92, 96, 119]));
    assert_eq!(layout::key(FN_INDEX).map(|k| k.id), Some("fn"));
}

#[test]
fn positions_in_key_units() {
    let at = |id| {
        let k = layout::find(id).unwrap();
        (k.x(), k.y(), k.width(), k.height())
    };
    assert_eq!(at("esc"), (0.0, 0.0, 1.0, 1.0));
    assert_eq!(at("f1"), (1.25, 0.0, 1.0, 1.0));
    assert_eq!(at("grave"), (0.0, 1.25, 1.0, 1.0));
    assert_eq!(at("backspace").2, 2.0);
    assert_eq!(at("tab"), (0.0, 2.25, 1.5, 1.0));
    assert_eq!(at("capslock").2, 1.75);
    assert_eq!(at("lshift").2, 2.25);
    assert_eq!(at("space").2, 6.25);
    assert_eq!(at("enter").2, 2.25);
    let (w, h) = layout::size();
    assert!((16.0..17.0).contains(&w), "width {w}");
    assert!((6.0..7.0).contains(&h), "height {h}");
    // Keys of one row never overlap.
    for a in layout::keys() {
        for b in layout::keys() {
            if a.index != b.index && a.y() == b.y() {
                assert!(
                    a.x() + a.width() <= b.x() || b.x() + b.width() <= a.x(),
                    "{} {}",
                    a.id,
                    b.id
                );
            }
        }
    }
}

#[test]
fn usage_page_parsing() {
    assert_eq!(parse_usage_page(&CONFIG_DESCRIPTOR), Some(0xFF13));
    assert_eq!(parse_usage_page(&SCREEN_DESCRIPTOR), Some(0xFF68));
    assert_eq!(parse_usage_page(&[0x05, 0x01, 0x09, 0x06]), Some(0x0001));
    assert_eq!(
        parse_usage_page(&[0x09, 0x06, 0x06, 0x0C]),
        None,
        "truncated"
    );
    assert_eq!(parse_usage_page(&[]), None);
}

fn candidate(node: &str, usb: &str, page: u16, descriptor: &[u8]) -> Candidate {
    Candidate {
        node: PathBuf::from(node),
        product_id: 0x8009,
        usage_page: Some(page),
        usb_device: PathBuf::from(usb),
        descriptor: descriptor.to_vec(),
    }
}

#[test]
fn node_selection() {
    let config = candidate("/dev/hidraw8", "/usb/3-1", 0xFF13, &CONFIG_DESCRIPTOR);
    let screen = candidate("/dev/hidraw7", "/usb/3-1", 0xFF68, &SCREEN_DESCRIPTOR);
    let other_screen = candidate("/dev/hidraw2", "/usb/3-2", 0xFF68, &SCREEN_DESCRIPTOR);
    let nodes = nodes_from(&[other_screen.clone(), screen.clone(), config.clone()]).unwrap();
    assert_eq!(nodes.config, PathBuf::from("/dev/hidraw8"));
    assert_eq!(nodes.screen, PathBuf::from("/dev/hidraw7"));
    assert!(
        nodes_from(&[config.clone(), other_screen]).is_err(),
        "different device"
    );
    assert!(
        nodes_from(std::slice::from_ref(&screen)).is_err(),
        "no config"
    );
    let family_a = candidate("/dev/hidraw9", "/usb/3-1", 0xFF67, &[]);
    assert!(nodes_from(&[config.clone(), screen.clone(), family_a]).is_err());
    let odd = candidate("/dev/hidraw7", "/usb/3-1", 0xFF68, &[0x06, 0x68, 0xFF]);
    assert!(nodes_from(&[config, odd]).is_err(), "unknown descriptor");
}
