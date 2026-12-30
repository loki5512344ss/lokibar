//! StatusNotifierItem host, plus a watcher of our own when none runs.

mod menu;
mod watcher;

use std::collections::HashMap;

use futures_util::StreamExt;
use zbus::fdo::{DBusProxy, PropertiesProxy, RequestNameFlags, RequestNameReply};
use zbus::message::{Message, Type};
use zbus::names::{InterfaceName, WellKnownName};
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant};

use crate::{Event, Shared, TrayItem, TrayStatus, icon, int, lock, string};

const ITEM: &str = "org.kde.StatusNotifierItem";

/// Where to reach a tray item.
#[derive(Debug, Clone)]
pub(crate) struct ItemRef {
    bus: String,
    unique: String,
    path: String,
    menu: Option<String>,
}

/// Runs the host until the connection closes.
pub(crate) async fn run(conn: &Connection, shared: &Shared) -> zbus::Result<()> {
    conn.object_server()
        .at(watcher::PATH, watcher::Watcher::default())
        .await?;
    let dbus = DBusProxy::new(conn).await?;
    let host = format!("org.kde.StatusNotifierHost-{}-1", std::process::id());
    dbus.request_name(
        WellKnownName::try_from(host.as_str())?,
        RequestNameFlags::DO_NOT_QUEUE,
    )
    .await?;

    let rule = |iface: &'static str| {
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(iface)
            .build()
    };
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .build()?;
    let mut signals = futures_util::stream::select(
        futures_util::stream::select(
            MessageStream::for_match_rule(owners, conn, None).await?,
            MessageStream::for_match_rule(rule(watcher::NAME)?, conn, None).await?,
        ),
        MessageStream::for_match_rule(rule(ITEM)?, conn, None).await?,
    );

    let mut own_watcher = connect(conn, &dbus, shared, &host).await?;
    while let Some(msg) = signals.next().await {
        let Ok(msg) = msg else { continue };
        let header = msg.header();
        let member = header.member().map(|m| m.to_string()).unwrap_or_default();
        match header.interface().map(|i| i.as_str()) {
            Some("org.freedesktop.DBus") => {
                let Ok((name, _old, new)) = msg.body().deserialize::<(String, String, String)>()
                else {
                    continue;
                };
                if name == watcher::NAME {
                    if new.is_empty() || !own_watcher {
                        match connect(conn, &dbus, shared, &host).await {
                            Ok(own) => own_watcher = own,
                            Err(e) => shared.send(Event::Error(format!("tray: {e}"))),
                        }
                    }
                } else if new.is_empty() {
                    if own_watcher && let Err(e) = watcher::forget(conn, &name).await {
                        shared.send(Event::Error(format!("tray: {e}")));
                    }
                    remove_owned_by(shared, &name);
                }
            }
            Some(watcher::NAME) => {
                let Ok(address) = msg.body().deserialize::<String>() else {
                    continue;
                };
                match member.as_str() {
                    "StatusNotifierItemRegistered" => refresh(conn, shared, &address).await,
                    "StatusNotifierItemUnregistered" => remove(shared, &address),
                    _ => {}
                }
            }
            Some(ITEM) => {
                if let Some(address) = find(shared, &msg) {
                    refresh(conn, shared, &address).await;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Becomes the watcher if the name is free, registers as host and loads all items.
///
/// Returns whether the watcher is ours.
async fn connect(
    conn: &Connection,
    dbus: &DBusProxy<'_>,
    shared: &Shared,
    host: &str,
) -> zbus::Result<bool> {
    let reply = dbus
        .request_name(
            WellKnownName::try_from(watcher::NAME)?,
            RequestNameFlags::DO_NOT_QUEUE,
        )
        .await?;
    let ours = matches!(
        reply,
        RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
    );
    let call = conn
        .call_method(
            Some(watcher::NAME),
            watcher::PATH,
            Some(watcher::NAME),
            "RegisterStatusNotifierHost",
            &host,
        )
        .await;
    // The watcher may have just quit; its successor triggers another connect.
    if call.is_err() {
        return Ok(ours);
    }
    let props = PropertiesProxy::builder(conn)
        .destination(watcher::NAME)
        .path(watcher::PATH)
        .build()
        .await?;
    let registered = props
        .get(
            InterfaceName::try_from(watcher::NAME)?,
            "RegisteredStatusNotifierItems",
        )
        .await?;
    let registered: Vec<String> = crate::items(&registered)
        .iter()
        .filter_map(string)
        .collect();
    let stale: Vec<String> = lock(&shared.tray)
        .keys()
        .filter(|a| !registered.contains(a))
        .cloned()
        .collect();
    for address in stale {
        remove(shared, &address);
    }
    for address in registered {
        refresh(conn, shared, &address).await;
    }
    Ok(ours)
}

/// Finds the address of the item that sent a signal.
fn find(shared: &Shared, msg: &Message) -> Option<String> {
    let header = msg.header();
    let sender = header.sender()?.as_str();
    let path = header.path()?.as_str();
    lock(&shared.tray)
        .iter()
        .find(|(_, r)| r.unique == sender && r.path == path)
        .map(|(a, _)| a.clone())
}

/// Reloads an item and sends it; an item that does not answer is dropped.
async fn refresh(conn: &Connection, shared: &Shared, address: &str) {
    match load(conn, address).await {
        Ok((item, item_ref)) => {
            lock(&shared.tray).insert(address.to_owned(), item_ref);
            shared.send(Event::TrayItem(item));
        }
        Err(_) => remove(shared, address),
    }
}

fn remove(shared: &Shared, address: &str) {
    if lock(&shared.tray).remove(address).is_some() {
        shared.send(Event::TrayItemRemoved(address.to_owned()));
    }
}

fn remove_owned_by(shared: &Shared, name: &str) {
    let gone: Vec<String> = lock(&shared.tray)
        .iter()
        .filter(|(_, r)| r.bus == name || r.unique == name)
        .map(|(a, _)| a.clone())
        .collect();
    for address in gone {
        remove(shared, &address);
    }
}

async fn load(conn: &Connection, address: &str) -> zbus::Result<(TrayItem, ItemRef)> {
    let (bus, path) = watcher::split(address);
    let unique = match bus.starts_with(':') {
        true => bus.to_owned(),
        false => DBusProxy::new(conn)
            .await?
            .get_name_owner(bus.try_into()?)
            .await?
            .to_string(),
    };
    let props = PropertiesProxy::builder(conn)
        .destination(unique.clone())
        .path(path.to_owned())
        .build()
        .await?;
    let all = props.get_all(InterfaceName::try_from(ITEM)?).await?;
    let menu = all
        .get("Menu")
        .and_then(|v| string(v))
        .filter(|m| m != "/" && m != "/NO_DBUSMENU");
    let item = TrayItem {
        address: address.to_owned(),
        id: get_str(&all, "Id"),
        title: title(&all),
        status: match get_str(&all, "Status").as_str() {
            "Passive" => TrayStatus::Passive,
            "NeedsAttention" => TrayStatus::NeedsAttention,
            _ => TrayStatus::Active,
        },
        icon: all
            .get("IconPixmap")
            .and_then(|v| icon::from_pixmaps(v))
            .or_else(|| {
                let theme = get_str(&all, "IconThemePath");
                icon::lookup(&get_str(&all, "IconName"), Some(&theme))
            }),
        has_menu: menu.is_some(),
        item_is_menu: all.get("ItemIsMenu").and_then(|v| int(v)) == Some(1),
    };
    let item_ref = ItemRef {
        bus: bus.to_owned(),
        unique,
        path: path.to_owned(),
        menu,
    };
    Ok((item, item_ref))
}

fn get_str(all: &HashMap<String, OwnedVariant>, key: &str) -> String {
    all.get(key).and_then(|v| string(v)).unwrap_or_default()
}

/// `Title`, else the title of `ToolTip` `(sa(iiay)ss)`.
fn title(all: &HashMap<String, OwnedVariant>) -> String {
    let title = get_str(all, "Title");
    if !title.is_empty() {
        return title;
    }
    match all.get("ToolTip").map(|v| crate::plain(v)) {
        Some(zbus::Variant::Structure(s)) => s.fields().get(2).and_then(string),
        _ => None,
    }
    .unwrap_or_default()
}

fn target(shared: &Shared, address: &str) -> Option<ItemRef> {
    lock(&shared.tray).get(address).cloned()
}

/// Calls `Activate(x, y)` on an item.
pub(crate) async fn activate(
    conn: &Connection,
    shared: &Shared,
    address: &str,
    x: i32,
    y: i32,
) -> zbus::Result<()> {
    let Some(r) = target(shared, address) else {
        return Ok(());
    };
    conn.call_method(
        Some(r.unique.as_str()),
        r.path.as_str(),
        Some(ITEM),
        "Activate",
        &(x, y),
    )
    .await?;
    Ok(())
}

/// Fetches the menu of an item and sends [`Event::TrayMenu`].
pub(crate) async fn menu(conn: &Connection, shared: &Shared, address: &str) -> zbus::Result<()> {
    let Some(r) = target(shared, address) else {
        return Ok(());
    };
    let Some(path) = r.menu else { return Ok(()) };
    let items = menu::layout(conn, &r.unique, &path).await?;
    shared.send(Event::TrayMenu {
        address: address.to_owned(),
        items,
    });
    Ok(())
}

/// Clicks menu entry `id` of an item.
pub(crate) async fn menu_click(
    conn: &Connection,
    shared: &Shared,
    address: &str,
    id: i32,
) -> zbus::Result<()> {
    let Some(r) = target(shared, address) else {
        return Ok(());
    };
    let Some(path) = r.menu else { return Ok(()) };
    menu::click(conn, &r.unique, &path, id).await
}
