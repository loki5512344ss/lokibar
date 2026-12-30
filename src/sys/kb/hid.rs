//! Linux key codes, HID usages and their short names.

/// (evdev code, HID usage, name). Letters, digits, F1..F12 and the keypad are
/// generated in [`usage`] and [`name`].
const TABLE: [(u32, u8, &str); 52] = [
    (1, 0x29, "Esc"),
    (12, 0x2D, "-"),
    (13, 0x2E, "="),
    (14, 0x2A, "⌫"),
    (15, 0x2B, "Tab"),
    (26, 0x2F, "["),
    (27, 0x30, "]"),
    (28, 0x28, "Enter"),
    (29, 0xE0, "Ctrl"),
    (39, 0x33, ";"),
    (40, 0x34, "'"),
    (41, 0x35, "`"),
    (42, 0xE1, "Shift"),
    (43, 0x31, "\\"),
    (51, 0x36, ","),
    (52, 0x37, "."),
    (53, 0x38, "/"),
    (54, 0xE5, "Shift"),
    (55, 0x55, "Num*"),
    (56, 0xE2, "Alt"),
    (57, 0x2C, "Space"),
    (58, 0x39, "Caps"),
    (69, 0x53, "NumLk"),
    (70, 0x47, "ScrLk"),
    (74, 0x56, "Num-"),
    (78, 0x57, "Num+"),
    (83, 0x63, "Num."),
    (86, 0x64, "<>"),
    (87, 0x44, "F11"),
    (88, 0x45, "F12"),
    (96, 0x58, "NumEnter"),
    (97, 0xE4, "Ctrl"),
    (98, 0x54, "Num/"),
    (99, 0x46, "PrtSc"),
    (100, 0xE6, "Alt"),
    (102, 0x4A, "Home"),
    (103, 0x52, "↑"),
    (104, 0x4B, "PgUp"),
    (105, 0x50, "←"),
    (106, 0x4F, "→"),
    (107, 0x4D, "End"),
    (108, 0x51, "↓"),
    (109, 0x4E, "PgDn"),
    (110, 0x49, "Ins"),
    (111, 0x4C, "Del"),
    (119, 0x48, "Pause"),
    (125, 0xE3, "Win"),
    (126, 0xE7, "Win"),
    (127, 0x65, "Menu"),
    (79, 0x59, "Num1"),
    (80, 0x5A, "Num2"),
    (81, 0x5B, "Num3"),
];

/// Rows of letters in evdev order: Q row from 16, A row from 30, Z row from 44.
const LETTER_ROWS: [(u32, &str); 3] = [(16, "qwertyuiop"), (30, "asdfghjkl"), (44, "zxcvbnm")];
/// Keypad 4..9 and 0 in evdev order (71..=77 skips 74, 82 is 0).
const KEYPAD: [(u32, u8); 7] = [
    (71, 0x5F),
    (72, 0x60),
    (73, 0x61),
    (75, 0x5C),
    (76, 0x5D),
    (77, 0x5E),
    (82, 0x62),
];

/// Consumer usages that media keys produce, by evdev code.
const MEDIA: [(u32, u16); 6] = [
    (113, 0xE2),
    (114, 0xEA),
    (115, 0xE9),
    (163, 0xB5),
    (164, 0xCD),
    (165, 0xB6),
];

/// What a pressed key means to the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Usage(u8),
    Media(u16),
}

/// The HID meaning of an evdev key code.
pub fn pressed(code: u32) -> Option<Pressed> {
    if let Some(&(_, usage)) = MEDIA.iter().find(|(c, _)| *c == code) {
        return Some(Pressed::Media(usage));
    }
    usage(code).map(Pressed::Usage)
}

/// HID keyboard usage of an evdev key code.
pub fn usage(code: u32) -> Option<u8> {
    let small = u8::try_from(code).ok()?;
    match code {
        // 1..9 then 0.
        2..=10 => return Some(small - 2 + 0x1E),
        11 => return Some(0x27),
        59..=68 => return Some(small - 59 + 0x3A),
        183..=194 => return Some(small - 183 + 0x68),
        _ => {}
    }
    for (start, row) in LETTER_ROWS {
        if let Some(letter) = row.as_bytes().get(code.wrapping_sub(start) as usize) {
            return Some(0x04 + (letter - b'a'));
        }
    }
    if let Some(&(_, u)) = KEYPAD.iter().find(|(c, _)| *c == code) {
        return Some(u);
    }
    TABLE.iter().find(|(c, ..)| *c == code).map(|&(_, u, _)| u)
}

/// Modifier bit of a modifier usage (`E0`..=`E7`).
pub fn modifier(usage: u8) -> Option<u8> {
    (0xE0..=0xE7).contains(&usage).then(|| 1 << (usage - 0xE0))
}

/// Short name of a HID keyboard usage.
pub fn name(usage: u8) -> String {
    match usage {
        0x04..=0x1D => char::from(b'A' + usage - 0x04).to_string(),
        0x1E..=0x26 => char::from(b'1' + usage - 0x1E).to_string(),
        0x27 => "0".into(),
        0x3A..=0x43 => format!("F{}", usage - 0x39),
        0x68..=0x73 => format!("F{}", usage - 0x68 + 13),
        0x59..=0x61 => format!("Num{}", usage - 0x58),
        0x62 => "Num0".into(),
        _ => TABLE
            .iter()
            .find(|(_, u, _)| *u == usage)
            .map_or_else(|| format!("{usage:02X}"), |(.., n)| (*n).to_owned()),
    }
}

/// Modifier names of a bit mask, left and right merged.
pub fn mods_name(mods: u8) -> String {
    let both = mods | (mods >> 4);
    [
        (0x01, "Ctrl"),
        (0x02, "Shift"),
        (0x04, "Alt"),
        (0x08, "Win"),
    ]
    .iter()
    .filter(|(bit, _)| both & bit != 0)
    .map(|(_, n)| *n)
    .collect::<Vec<_>>()
    .join("+")
}

/// `Ctrl+Shift+T`, `Ctrl`, `F5`.
pub fn combo(mods: u8, usage: u8) -> String {
    let mods = mods_name(mods);
    match (mods.is_empty(), usage) {
        (_, 0) => mods,
        (true, _) => name(usage),
        (false, _) => format!("{mods}+{}", name(usage)),
    }
}
