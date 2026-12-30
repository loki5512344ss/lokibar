use std::sync::mpsc;
use std::time::Duration;

use ak820::{Keyboard, Layer, Recorder};
use lokibar::sys::kb::saved::Night;
use lokibar::sys::kb::worker::wave_frame;
use lokibar::sys::kb::{Bind, Board, Event, Job, Page, Part, Saved, Worker, hid};
use lokibar::ui::canvas::{Area, Canvas, Text};
use lokibar::ui::panels::{self, Ctx};
use lokibar::ui::theme::Theme;
use lokibar::ui::{Model, Panel};

const ACCENT: [u8; 3] = [0x12, 0x34, 0x56];

#[test]
fn saved_state_survives_json() {
    let mut saved = Saved::default();
    saved.paint.insert(56, [1, 2, 3]);
    saved
        .keys
        .normal
        .insert(55, Bind::Key { mods: 1, usage: 4 });
    saved
        .keys
        .fn_layer
        .insert(2, Bind::Text("hi there!".into()));
    saved.system.sleep = 30;
    let text = serde_json::to_string(&saved).expect("serialises");
    assert_eq!(Saved::parse(&text), Some(saved));
    // Old or partial files keep the defaults for missing fields.
    let partial = Saved::parse(r#"{"follow":true}"#).expect("parses");
    assert!(partial.follow);
    assert_eq!(partial.light, Saved::default().light);
}

#[test]
fn texts_become_macros_and_tables_upload() {
    let mut saved = Saved::default();
    saved.keys.normal.insert(20, Bind::Text("abc".into()));
    saved.keys.fn_layer.insert(21, Bind::Text("x".into()));
    saved.keys.normal.insert(22, Bind::Media(0xCD));
    let map = saved.keys.keymap().expect("valid keymap");
    assert_eq!(map.macros().len(), 2);
    let mut kb = Keyboard::new(Recorder::new());
    kb.set_keymap(&map).expect("recorder accepts");
    assert!(!kb.transport().features().is_empty());

    saved.keys.normal.insert(23, Bind::Text("привет".into()));
    assert!(saved.keys.keymap().is_err());
}

#[test]
fn evdev_codes_map_to_hid() {
    assert_eq!(hid::usage(30), Some(0x04));
    assert_eq!(hid::usage(50), Some(0x10));
    assert_eq!(hid::usage(2), Some(0x1E));
    assert_eq!(hid::usage(11), Some(0x27));
    assert_eq!(hid::usage(59), Some(0x3A));
    assert_eq!(hid::usage(87), Some(0x44));
    assert_eq!(hid::usage(183), Some(0x68));
    assert_eq!(hid::usage(29), Some(0xE0));
    assert_eq!(hid::usage(76), Some(0x5D));
    assert_eq!(hid::modifier(0xE5), Some(0x20));
    assert_eq!(hid::modifier(0x04), None);
    assert_eq!(hid::pressed(164), Some(hid::Pressed::Media(0xCD)));
    assert_eq!(hid::combo(0x03, 0x17), "Ctrl+Shift+T");
    assert_eq!(hid::combo(0x40, 0), "Alt");
    assert_eq!(hid::combo(0, 0x45), "F12");
}

#[test]
fn drafts_are_written_once_and_kept() {
    let mut board = Board::new(Saved::default());
    assert!(!board.dirty(Page::Light));
    board.effect(1);
    board.follow(ACCENT);
    assert!(board.dirty(Page::Light));
    let Some(Job::Lighting(lighting, Part::Light)) = board.job(Page::Light, ACCENT) else {
        panic!("expected a lighting job");
    };
    assert_eq!((lighting.color.r, lighting.color.g), (0x12, 0x34));
    // Nothing else starts while a write runs.
    assert!(board.clock().is_none());
    assert!(board.event(Event::Done(Part::Light)));
    assert!(!board.dirty(Page::Light));
    assert_eq!(board.saved.applied, Some(ACCENT));
    // The same accent needs no write; a new one does.
    assert!(board.follow_job(ACCENT).is_none());
    let other = [9, 9, 9];
    assert!(matches!(
        board.follow_job(other),
        Some(Job::Lighting(_, Part::Follow))
    ));
    board.event(Event::Done(Part::Follow));
    assert_eq!(board.saved.light.color, other);
    assert_eq!(board.draft.light.color, other);
    assert!(!board.dirty(Page::Light));
}

#[test]
fn keys_respect_layers_and_reset_asks_twice() {
    let mut board = Board::new(Saved::default());
    board.page = Page::Keys;
    board.press(1, ACCENT);
    board.layer = Layer::Fn;
    board.bind(Some(Bind::Disabled));
    assert!(
        board.draft.keys.fn_layer.is_empty(),
        "Esc is fixed on the Fn layer"
    );
    board.layer = Layer::Normal;
    board.bind(Some(Bind::Disabled));
    assert_eq!(board.draft.keys.normal.get(&1), Some(&Bind::Disabled));
    board.reset_keys();
    assert!(board.armed && !board.draft.keys.normal.is_empty());
    board.reset_keys();
    assert!(board.draft.keys.normal.is_empty());
}

#[test]
fn painting_switches_to_custom_colours() {
    let mut board = Board::new(Saved::default());
    board.press(56, ACCENT);
    assert!(board.draft.custom);
    assert!(
        matches!(board.job(Page::Light, ACCENT), Some(Job::Paint(c, _, Part::Light)) if c.len() == 1)
    );
    board.event(Event::Failed(Part::Light, lokibar::sys::kb::Fault::Missing));
    assert!(!board.saved.custom);
    assert!(board.busy.is_none());
}

#[test]
fn dry_worker_reports_progress_and_results() {
    let (tx, rx) = mpsc::channel();
    let worker = Worker::with_mode(true, move |e| {
        let _ = tx.send(e);
    });
    let frame =
        ak820::screen::Frame::from_rgb565(vec![0; ak820::screen::FRAME_BYTES], 100).expect("frame");
    assert!(worker.send(Job::Screen(vec![frame])));
    let wait = Duration::from_secs(10);
    let first = rx.recv_timeout(wait).expect("event");
    assert!(matches!(first, Event::Progress(1, _)));
    let last = std::iter::from_fn(|| rx.recv_timeout(wait).ok())
        .find(|e| !matches!(e, Event::Progress(..)));
    assert_eq!(last, Some(Event::Done(Part::Screen)));
}

#[test]
fn panel_draws_every_page() {
    // Build sandboxes have no fonts to draw text with.
    if cosmic_text::FontSystem::new().db().is_empty() {
        return;
    }
    let mut text = Text::default();
    let theme = Theme::default();
    let mut model = Model::default();
    if std::env::var_os("LOKIBAR_SNAPSHOTS").is_some() {
        // Real pictures only when looking at the result by eye.
        model.kb.pictures = lokibar::sys::kb::media::list();
        model.kb.preview = model
            .kb
            .pictures
            .first()
            .and_then(|p| lokibar::sys::kb::media::preview(&p.path).ok());
    }
    model
        .kb
        .draft
        .keys
        .normal
        .insert(55, Bind::Key { mods: 1, usage: 6 });
    model.kb.key = Some(55);
    let (w, h) = panels::size(Panel::Keyboard, &model);
    for page in Page::ALL {
        model.kb.page = page;
        let Some(mut pixmap) = tiny_skia::Pixmap::new(w as u32, h as u32) else {
            panic!("pixmap");
        };
        let [r, g, b] = theme.background;
        pixmap.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
        let mut canvas = Canvas {
            pixmap: &mut pixmap,
            text: &mut text,
        };
        let ctx = Ctx {
            theme,
            model: &model,
            area: Area::new(0.0, 0.0, w, h),
            alpha: 255,
        };
        let mut regions = Vec::new();
        panels::draw(Panel::Keyboard, &mut canvas, ctx, &mut regions);
        assert!(regions.len() > 3, "{page:?} has controls");
        if let Some(dir) = std::env::var_os("LOKIBAR_SNAPSHOTS") {
            let path = std::path::Path::new(&dir).join(format!("keyboard-{page:?}.png"));
            pixmap.save_png(path).expect("snapshot written");
        }
    }
}

#[test]
fn night_schedule_decides_only_on_transitions() {
    let night = Night::default();
    let at = |h: u16, m: u16| h * 60 + m;
    assert!(night.covers(at(19, 0)) && night.covers(at(23, 59)) && night.covers(at(0, 0)));
    assert!(night.covers(at(7, 59)) && !night.covers(at(8, 0)) && !night.covers(at(18, 59)));
    // Lit in the evening: put out. Already dark: leave alone. Morning: bring back.
    assert_eq!(night.step(at(19, 0), false), Some(true));
    assert_eq!(night.step(at(22, 30), true), None);
    assert_eq!(night.step(at(8, 0), true), Some(false));
    assert_eq!(night.step(at(12, 0), false), None);
    // Started or woken up in the middle of the night.
    assert_eq!(night.step(at(3, 0), false), Some(true));
    // A night inside one day, and the switch turned off while dark.
    let day = Night {
        on: true,
        off: at(1, 0),
        back: at(5, 0),
    };
    assert!(day.covers(at(2, 0)) && !day.covers(at(6, 0)));
    let off = Night { on: false, ..night };
    assert_eq!(off.step(at(23, 0), true), Some(false));
    assert_eq!(off.step(at(23, 0), false), None);
}

#[test]
fn night_writes_once_and_keeps_changes_for_the_morning() {
    let mut board = Board::new(Saved::default());
    let evening = 20 * 60;
    let Some(Job::Lighting(off, Part::Night(true))) = board.night_job(evening) else {
        panic!("expected the light to go out");
    };
    assert_eq!(off.effect, ak820::Effect::Off);
    assert!(board.event(Event::Done(Part::Night(true))));
    assert!(board.saved.dark);
    assert!(board.night_job(evening + 1).is_none());
    // Edits at night are kept without a write.
    board.effect(1);
    assert!(board.job(Page::Light, ACCENT).is_none());
    assert!(board.take_changed());
    assert_eq!(board.saved.light.effect, 1);
    // At night the wave runs over dark keys.
    assert!(matches!(board.flash_job(ACCENT), Some(Job::Flash(_, base)) if base.is_empty()));
    board.toggle_flash();
    assert!(board.flash_job(ACCENT).is_none());
    let Some(Job::Lighting(back, Part::Night(false))) = board.night_job(8 * 60) else {
        panic!("expected the light back");
    };
    assert_eq!(back.effect, ak820::Effect::Static);
}

#[test]
fn the_wave_starts_in_the_middle_and_leaves() {
    let white = ak820::Rgb::new(255, 255, 255);
    let lit = |t: f32| {
        let frame = wave_frame(t, white, &[]);
        frame.iter().filter(|(_, c)| c.r > 128).count()
    };
    let start = lit(0.0);
    assert!(start > 0 && start < 10);
    assert!(lit(0.3) > 0);
    assert_eq!(lit(3.0), 0);
}
