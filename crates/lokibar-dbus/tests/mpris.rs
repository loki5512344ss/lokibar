mod common;

use std::collections::HashMap;

use common::{Bus, wait};
use lokibar_dbus::{Event, PlaybackStatus};
use zbus::object_server::SignalEmitter;
use zbus::{OwnedVariant, Variant, interface};

struct Player {
    playing: bool,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    async fn play_pause(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.playing = !self.playing;
        self.playback_status_changed(&emitter)
            .await
            .expect("signal");
    }

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        if self.playing { "Playing" } else { "Paused" }
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        let artists = vec!["Alice".to_owned(), "Bob".to_owned()];
        [
            ("xesam:title", Variant::from("Song")),
            ("xesam:artist", Variant::from(artists)),
            ("mpris:artUrl", Variant::from("file:///tmp/a.png")),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.try_into_owned().expect("owned")))
        .collect()
    }
}

#[test]
fn follows_player_and_toggles_it() {
    let bus = Bus::start();
    let (handle, rx) = bus.spawn();
    wait(&rx, |e| matches!(e, Event::Media(None)).then_some(()));

    let player = zbus::block_on(
        zbus::connection::Builder::address(bus.address.as_str())
            .name("org.mpris.MediaPlayer2.test")
            .serve_at("/org/mpris/MediaPlayer2", Player { playing: true })
            .build(),
    )
    .expect("player");

    let media = wait(&rx, |e| match e {
        Event::Media(Some(m)) => Some(m),
        _ => None,
    });
    assert_eq!(media.player, "org.mpris.MediaPlayer2.test");
    assert_eq!(media.title, "Song");
    assert_eq!(media.artist, "Alice, Bob");
    assert_eq!(media.art_url.as_deref(), Some("file:///tmp/a.png"));
    assert_eq!(media.status, PlaybackStatus::Playing);

    handle.play_pause();
    wait(&rx, |e| match e {
        Event::Media(Some(m)) if m.status == PlaybackStatus::Paused => Some(()),
        _ => None,
    });

    drop(player);
    wait(&rx, |e| matches!(e, Event::Media(None)).then_some(()));
}
