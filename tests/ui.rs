use lokibar::hypr::{State, is_workspace_event};
use lokibar::sys::apps::{Category, Entry, parse, search};
use lokibar::sys::stats::{parse_cpu, parse_memory, parse_routes, parse_volume};
use lokibar::ui::anim::Spring;
use lokibar::ui::panels::month_grid;
use lokibar::ui::theme::Theme;

#[test]
fn spring_overshoots_and_settles() {
    let mut spring = Spring::new(0.0);
    spring.target = 10.0;
    let mut peak = 0.0_f32;
    let mut frames = 0;
    while spring.step(1.0 / 120.0) {
        peak = peak.max(spring.value);
        frames += 1;
        assert!(frames < 240, "spring did not settle in 2 s");
    }
    assert!(peak > 10.0);
    assert_eq!(spring.value, 10.0);
}

#[test]
fn theme_reads_foot_palette() {
    let theme = Theme::parse("background=000102\nregular3=a0b0c0\nforeground=oops\n");
    assert_eq!(theme.background, [0, 1, 2]);
    assert_eq!(theme.accent, [0xa0, 0xb0, 0xc0]);
    assert_eq!(theme.foreground, Theme::default().foreground);
}

#[test]
fn workspaces_are_split_by_monitor() {
    let json = r#"[{"id":2,"name":"2","monitor":"A","windows":0},
        {"name":"special:y","monitor":"A","windows":1},
        {"id":1,"name":"1","monitor":"A","windows":1},
        {"id":1001,"name":"1","monitor":"B","windows":1}]"#;
    let state = State {
        workspaces: serde_json::from_str(json).expect("valid json"),
        monitors: Vec::new(),
    };
    let ids: Vec<_> = state.on_monitor("A").iter().map(|w| w.id).collect();
    assert_eq!(ids, [1, 2]);
}

#[test]
fn only_relevant_events_refresh() {
    assert!(is_workspace_event("activewindow>>a,b\nworkspace>>2\n"));
    assert!(!is_workspace_event("activewindow>>a,b\n"));
}

#[test]
fn system_readings_are_parsed() {
    assert_eq!(parse_cpu("cpu 1 2 3 4 5 6 7 8 9 10\n"), (9, 36));
    let (used, total) = parse_memory("MemTotal: 2097152 kB\nMemAvailable: 1048576 kB\n");
    assert_eq!((used, total), (1.0, 2.0));
    let routes = "h\neth0 00000000 x\neth0 0001A8C0 x\nusb0 00000000 x\n";
    assert_eq!(parse_routes(routes), ["eth0", "usb0"]);
    assert_eq!(parse_volume("Volume: 0.40 [MUTED]"), Some((40, true)));
}

#[test]
fn desktop_entries_are_filtered_and_ranked() {
    let text = "[Desktop Entry]\nType=Application\nName=Fire\nName[ru]=Огонь\nExec=fire %u\n\
                [Desktop Action x]\nName=other\n";
    let app = parse(text).expect("visible entry");
    assert_eq!((app.name.as_str(), app.exec.as_str()), ("Огонь", "fire"));
    assert!(parse("[Desktop Entry]\nName=a\nExec=a\nNoDisplay=true\n").is_none());
    let apps: Vec<Entry> = ["Campfire", "Firefox"]
        .iter()
        .map(|n| Entry {
            name: (*n).to_owned(),
            exec: String::new(),
            icon: String::new(),
            terminal: false,
            category: Category::All,
        })
        .collect();
    let names: Vec<_> = search(&apps, "fire", Category::All)
        .iter()
        .map(|a| &a.name)
        .collect();
    assert_eq!(names, ["Firefox", "Campfire"]);
}

#[test]
fn calendar_crosses_years() {
    // January 2027 starts on a Friday.
    assert_eq!(month_grid(2026, 12, 1), Some((2027, 1, 4, 31)));
}

#[test]
fn mouse_battery_report() {
    use lokibar::sys::battery::parse as battery;
    let charge = battery(&[3, 0x55, 0x40, 1, 88]).expect("battery frame");
    assert_eq!((charge.percent, charge.charging), (88, false));
    assert_eq!(battery(&[3, 0x55, 0x12, 1, 88]), None);
}

#[test]
fn launcher_tabs() {
    let game = parse("[Desktop Entry]\nName=g\nExec=g\nCategories=Game;\n").expect("entry");
    assert_eq!(game.category, Category::Games);
    let apps = [game];
    assert!(search(&apps, "", Category::Work).is_empty());
    assert_eq!(search(&apps, "g", Category::Work).len(), 1);
    assert_eq!(Category::All.step(-1), Category::Work);
}
