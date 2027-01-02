use lokibar::sys::data::{clips, lyrics, net, parse_reading, weather};
use lokibar::sys::system::parse_gpu;
use lokibar::ui::{Panel, Tab};

#[test]
fn command_line_names_open_panels_and_tabs() {
    assert_eq!(Panel::parse("day"), Some((Panel::Control, Some(Tab::Day))));
    assert_eq!(Panel::parse("clipboard"), Some((Panel::Clipboard, None)));
    assert_eq!(Panel::parse("nonsense"), None);
    assert_eq!(Tab::Home.step(-1), Tab::System);
}

#[test]
fn clipboard_lines_are_told_apart() {
    assert_eq!(clips::parse_line("7\thello"), Some(("hello".into(), false)));
    let (text, image) = clips::parse_line("8\t[[ binary data 2 KiB png 4x4 ]]").expect("line");
    assert!(image);
    assert_eq!(text, "Картинка 2 KiB png 4x4");
}

#[test]
fn lyrics_follow_the_position() {
    let lines = lyrics::parse_lrc("[00:01.00] one\n[ar: x]\n[00:03.50] two\n");
    assert_eq!(lines, [(1000, "one".into()), (3500, "two".into())]);
    let song = lyrics::Lyrics {
        lines,
        synced: true,
        ..Default::default()
    };
    assert_eq!(song.current(500), None);
    assert_eq!(song.current(3600), Some(1));
}

#[test]
fn sockets_name_their_program() {
    let line = "tcp ESTAB 0 0 10.0.0.2:5000 1.2.3.4:443 users:((\"firefox\",pid=42,fd=9))";
    assert_eq!(net::parse_socket(line), Some(("firefox".into(), 42)));
    let local = line.replace("1.2.3.4", "127.0.0.1");
    assert_eq!(net::parse_socket(&local), None);
    let cgroup = "0::/user.slice/lk.slice/lk-vpn.slice/x.scope";
    assert_eq!(net::Route::of_cgroup(cgroup), net::Route::Vpn);
}

#[test]
fn readings_and_forecast_are_parsed() {
    let reading = parse_reading("44 3744 100\n").expect("reading");
    assert_eq!((reading.percent, reading.millivolts), (44, 3744));
    assert_eq!(parse_reading(""), None);
    let gpu = parse_gpu("7, 1024, 8192, 51\n").expect("gpu");
    assert_eq!((gpu.load, gpu.temp), (7, 51));
    let json = r#"{"current_condition":[{"temp_C":"3","FeelsLikeC":"1","humidity":"80",
        "windspeedKmph":"9","weatherCode":"113","lang_ru":[{"value":"Ясно"}]}],
        "weather":[{"date":"2026-12-30","mintempC":"-2","maxtempC":"4",
        "hourly":[{},{},{},{},{"weatherCode":"119"}]}]}"#;
    let weather = weather::parse(json).expect("forecast");
    assert_eq!((weather.temp, weather.days[0].code), (3, 119));
}

#[test]
fn wrapper_names_are_cleaned() {
    assert_eq!(net::program(".firefox-wrappe"), "firefox");
    assert_eq!(net::program(".Discord-wrapped"), "Discord");
    assert_eq!(net::program("my-wrapper"), "my-wrapper");
}

#[test]
fn city_file_gives_query_and_label() {
    assert_eq!(
        weather::parse_city("London\nЛондон\n"),
        Some(("London", "Лондон"))
    );
    assert_eq!(weather::parse_city("Oslo"), Some(("Oslo", "Oslo")));
    assert_eq!(weather::parse_city("\n"), None);
}

#[test]
fn playing_programs_come_from_pw_dump() {
    let dump = r#"[{"id":7,"info":{"props":{"media.class":"Stream/Output/Audio",
        "application.name":"WEBRTC VoiceEngine",
        "application.process.binary":".Discord-wrapped"},
        "params":{"Props":[{"channelVolumes":[0.125],"mute":true}]}}}]"#;
    let streams = lokibar::sys::audio::parse(dump);
    assert_eq!(streams[0].name, "Discord");
    assert_eq!((streams[0].volume, streams[0].muted), (50, true));
}

#[test]
fn process_stat_lines_are_parsed() {
    let line = "42 (a ) b) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 300 0";
    let (name, ticks, pages) = lokibar::sys::system::parse_stat(line).expect("stat");
    assert_eq!((name.as_str(), ticks, pages), ("a ) b", 23, 300));
}

#[test]
fn launcher_counts_and_times() {
    use lokibar::sys::tools::{Special, special};
    assert_eq!(special("2+2*2"), Some(Special::Sum("6".into())));
    assert_eq!(special("(1,5+1)/5"), Some(Special::Sum("0.5".into())));
    assert_eq!(special("таймер 5"), Some(Special::Timer(5)));
    assert_eq!(special("7"), None);
    assert_eq!(special("firefox"), None);
    assert_eq!(special("1/0"), None);
    assert_eq!(special(&"(".repeat(70)), None);
}

#[test]
fn emoji_are_found_in_both_languages() {
    use lokibar::sys::tools::emoji::search;
    let wave = search("waving hand", 1, &[])[0];
    assert_eq!(wave.shown(0), "👋");
    assert_eq!(wave.shown(5), "👋🏿");
    assert!(
        search("флаг польша", 1, &[])
            .iter()
            .any(|e| e.shown(3) == "🇵🇱")
    );
    let recent = ["👋".to_owned()];
    assert_eq!(search("", 0, &recent).len(), 1);
}

#[test]
fn outputs_skip_filters_and_mark_the_default() {
    let dump = r#"[
        {"id":58,"info":{"props":{"media.class":"Audio/Sink","node.name":"card","node.description":"Card"}}},
        {"id":52,"info":{"props":{"media.class":"Audio/Sink","node.name":"hdmi","node.nick":"PL2450H"}}},
        {"id":76,"info":{"props":{"media.class":"Audio/Sink","node.name":"fx","node.link-group":"fx"}}},
        {"id":30,"metadata":[{"key":"default.audio.sink","value":{"name":"hdmi"}}]}
    ]"#;
    let sinks = lokibar::sys::audio::parse_sinks(dump);
    let seen: Vec<_> = sinks.iter().map(|s| (s.name.as_str(), s.current)).collect();
    assert_eq!(seen, [("PL2450H", true), ("Card", false)]);
}
