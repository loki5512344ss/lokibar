//! MPRIS client: follows the most relevant player and controls it.

use std::collections::HashMap;

use futures_util::StreamExt;
use zbus::fdo::{DBusProxy, PropertiesProxy};
use zbus::message::Type;
use zbus::names::InterfaceName;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant};

use crate::{Event, Media, PlaybackStatus, Shared, items, lock, string};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// Watches players and sends [`Event::Media`] whenever the chosen player or its track changes.
pub(crate) async fn run(conn: &Connection, shared: &Shared) -> zbus::Result<()> {
    let changed = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .path(PATH)
        .build()?;
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg0ns("org.mpris.MediaPlayer2")
        .build()?;
    let changed = MessageStream::for_match_rule(changed, conn, None).await?;
    let owners = MessageStream::for_match_rule(owners, conn, None).await?;
    let mut signals = futures_util::stream::select(changed, owners);
    let dbus = DBusProxy::new(conn).await?;

    let mut last: Option<Media> = None;
    let mut first = true;
    loop {
        let previous = lock(&shared.player).clone();
        let now = match current(conn, &dbus, previous.as_deref()).await {
            Ok(now) => now,
            // A player vanished mid-query: keep going.
            Err(e) => {
                shared.send(Event::Error(format!("mpris: {e}")));
                last.clone()
            }
        };
        if first || now != last {
            *lock(&shared.player) = now.as_ref().map(|m| m.player.clone());
            shared.send(Event::Media(now.clone()));
            last = now;
            first = false;
        }
        if signals.next().await.is_none() {
            return Ok(());
        }
    }
}

/// Picks a playing player, else the previous one, else any.
async fn current(
    conn: &Connection,
    dbus: &DBusProxy<'_>,
    previous: Option<&str>,
) -> zbus::Result<Option<Media>> {
    let mut found = Vec::new();
    for name in dbus.list_names().await? {
        if !name.as_str().starts_with(PREFIX) {
            continue;
        }
        // A player that vanished or answers badly is skipped, not fatal.
        if let Ok(media) = query(conn, name.as_str()).await {
            found.push(media);
        }
    }
    let pick = found
        .iter()
        .position(|m| m.status == PlaybackStatus::Playing)
        .or_else(|| {
            found
                .iter()
                .position(|m| Some(m.player.as_str()) == previous)
        })
        .unwrap_or(0);
    Ok((pick < found.len()).then(|| found.swap_remove(pick)))
}

async fn query(conn: &Connection, player: &str) -> zbus::Result<Media> {
    let props = PropertiesProxy::builder(conn)
        .destination(player.to_owned())
        .path(PATH)
        .build()
        .await?;
    let all = props.get_all(InterfaceName::try_from(PLAYER)?).await?;
    Ok(parse(player, &all))
}

/// Builds a [`Media`] from the properties of `org.mpris.MediaPlayer2.Player`.
fn parse(player: &str, props: &HashMap<String, OwnedVariant>) -> Media {
    let status = match props
        .get("PlaybackStatus")
        .and_then(|v| string(v))
        .as_deref()
    {
        Some("Playing") => PlaybackStatus::Playing,
        Some("Paused") => PlaybackStatus::Paused,
        _ => PlaybackStatus::Stopped,
    };
    let mut media = Media {
        player: player.to_owned(),
        title: String::new(),
        artist: String::new(),
        status,
        art_url: None,
        url: None,
        length_us: None,
    };
    let Some(zbus::Variant::Dict(meta)) = props.get("Metadata").map(|v| crate::plain(v)) else {
        return media;
    };
    for (key, value) in meta.iter() {
        match string(key).as_deref() {
            Some("xesam:title") => media.title = string(value).unwrap_or_default(),
            Some("xesam:artist") => {
                let artists: Vec<String> = items(value).iter().filter_map(string).collect();
                media.artist = match artists.is_empty() {
                    true => string(value).unwrap_or_default(),
                    false => artists.join(", "),
                };
            }
            Some("mpris:artUrl") => media.art_url = string(value).filter(|s| !s.is_empty()),
            Some("xesam:url") => media.url = string(value).filter(|s| !s.is_empty()),
            Some("mpris:length") => media.length_us = crate::int(value),
            _ => {}
        }
    }
    media
}

/// Calls a no-argument method such as `PlayPause` on the current player.
pub(crate) async fn command(conn: &Connection, shared: &Shared, method: &str) -> zbus::Result<()> {
    let Some(player) = lock(&shared.player).clone() else {
        return Ok(());
    };
    conn.call_method(Some(player.as_str()), PATH, Some(PLAYER), method, &())
        .await?;
    Ok(())
}

/// Asks the current player how far into the track it is.
pub(crate) async fn position(conn: &Connection, shared: &Shared) -> zbus::Result<()> {
    let Some(player) = lock(&shared.player).clone() else {
        return Ok(());
    };
    // Players do not signal position changes, so it must never be cached.
    let props = PropertiesProxy::builder(conn)
        .destination(player)
        .path(PATH)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;
    let reply = props
        .get(InterfaceName::try_from(PLAYER)?, "Position")
        .await?;
    let Some(value) = crate::int(&reply) else {
        return Ok(());
    };
    shared.send(Event::Position(value));
    Ok(())
}
