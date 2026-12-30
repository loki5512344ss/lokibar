//! `com.canonical.dbusmenu` client: fetch a layout and click entries.

use std::time::{SystemTime, UNIX_EPOCH};

use zbus::{Connection, Structure, Variant};

use crate::{MenuItem, Toggle, int, items, plain, string};

const IFACE: &str = "com.canonical.dbusmenu";

/// Fetches the whole menu under the root entry.
pub(crate) async fn layout(
    conn: &Connection,
    bus: &str,
    path: &str,
) -> zbus::Result<Vec<MenuItem>> {
    // Some apps build the menu lazily; a failure here is harmless.
    let _ = conn
        .call_method(Some(bus), path, Some(IFACE), "AboutToShow", &0i32)
        .await;
    let reply = conn
        .call_method(
            Some(bus),
            path,
            Some(IFACE),
            "GetLayout",
            &(0i32, -1i32, Vec::<&str>::new()),
        )
        .await?;
    let body = reply.body();
    let body: Structure<'_> = body.deserialize()?;
    // The body is (revision, layout).
    Ok(body
        .fields()
        .get(1)
        .and_then(parse)
        .map(|m| m.children)
        .unwrap_or_default())
}

/// Sends a `clicked` event for entry `id`.
pub(crate) async fn click(conn: &Connection, bus: &str, path: &str, id: i32) -> zbus::Result<()> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or_default();
    conn.call_method(
        Some(bus),
        path,
        Some(IFACE),
        "Event",
        &(id, "clicked", Variant::I32(0), time),
    )
    .await?;
    Ok(())
}

/// Parses one `(ia{sv}av)` node; invisible entries give `None`.
fn parse(node: &Variant<'_>) -> Option<MenuItem> {
    let Variant::Structure(s) = plain(node) else {
        return None;
    };
    let [id, props, children] = s.fields() else {
        return None;
    };
    let mut item = MenuItem {
        id: i32::try_from(int(id)?).ok()?,
        label: String::new(),
        separator: false,
        enabled: true,
        toggle: Toggle::None,
        children: items(children).iter().filter_map(parse).collect(),
    };
    let mut toggle_type = String::new();
    let mut toggle_on = false;
    if let Variant::Dict(props) = plain(props) {
        for (key, value) in props.iter() {
            match string(key).as_deref() {
                Some("label") => item.label = string(value).map(strip).unwrap_or_default(),
                Some("enabled") => item.enabled = int(value) != Some(0),
                Some("visible") if int(value) == Some(0) => return None,
                Some("type") => item.separator = string(value).as_deref() == Some("separator"),
                Some("toggle-type") => toggle_type = string(value).unwrap_or_default(),
                Some("toggle-state") => toggle_on = int(value) == Some(1),
                _ => {}
            }
        }
    }
    item.toggle = match toggle_type.as_str() {
        "checkmark" => Toggle::Check(toggle_on),
        "radio" => Toggle::Radio(toggle_on),
        _ => Toggle::None,
    };
    if item.separator {
        item.label.clear();
    }
    Some(item)
}

/// Removes mnemonic underscores; `__` stays as one `_`.
fn strip(label: String) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        match c {
            '_' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}
