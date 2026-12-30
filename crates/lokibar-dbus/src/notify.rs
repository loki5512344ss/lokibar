//! `org.freedesktop.Notifications` server that only takes the name while nobody else owns it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use zbus::fdo::{DBusProxy, RequestNameFlags, RequestNameReply};
use zbus::message::Type;
use zbus::names::{BusName, WellKnownName};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, interface};

use crate::{
    Action, CloseReason, Event, Notification, Shared, Timeout, Urgency, icon, int, string,
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// Serves the interface and owns the name whenever it is free.
pub(crate) async fn run(conn: &Connection, shared: &Arc<Shared>) -> zbus::Result<()> {
    let server = Server {
        shared: shared.clone(),
        last_id: 0,
    };
    conn.object_server().at(PATH, server).await?;
    let released = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, NAME)
        .arg(2, "")
        .build()?;
    let mut released = MessageStream::for_match_rule(released, conn, None).await?;
    let dbus = DBusProxy::new(conn).await?;
    let name = WellKnownName::try_from(NAME)?;
    let mut owned = None;
    loop {
        // No REPLACE_EXISTING: a running daemon keeps the name.
        let reply = dbus
            .request_name(name.clone(), RequestNameFlags::DO_NOT_QUEUE)
            .await?;
        let now = matches!(
            reply,
            RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
        );
        if owned != Some(now) {
            shared.send(Event::NotificationServer(now));
            owned = Some(now);
        }
        if now {
            return Ok(());
        }
        if released.next().await.is_none() {
            return Ok(());
        }
    }
}

struct Server {
    shared: Arc<Shared>,
    last_id: u32,
}

#[interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "actions", "icon-static", "persistence"]
    }

    #[expect(clippy::too_many_arguments, reason = "fixed by the D-Bus spec")]
    fn notify(
        &mut self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        let id = match replaces_id {
            0 => {
                self.last_id = self.last_id.wrapping_add(1).max(1);
                self.last_id
            }
            id => id,
        };
        let urgency = match hints.get("urgency").and_then(|v| int(v)) {
            Some(0) => Urgency::Low,
            Some(2) => Urgency::Critical,
            _ => Urgency::Normal,
        };
        let timeout = match expire_timeout {
            0 => Timeout::Never,
            t if t < 0 => Timeout::Default,
            t => Timeout::After(Duration::from_millis(t.unsigned_abs().into())),
        };
        let actions = actions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, label]| Action {
                key: key.clone(),
                label: label.clone(),
            })
            .collect();
        self.shared.send(Event::Notification(Notification {
            id,
            icon: image(&hints, &app_icon),
            app_name,
            summary,
            body,
            timeout,
            urgency,
            actions,
        }));
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.shared.send(Event::NotificationClosed(id));
        // Reason 3: closed by a call to CloseNotification.
        Self::notification_closed(&emitter, id, 3).await?;
        Ok(())
    }

    #[zbus(out_args("name", "vendor", "version", "spec_version"))]
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("lokibar", "lokibar", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;
}

/// The image hints in order of the spec, then the application icon.
fn image(hints: &HashMap<String, OwnedVariant>, app_icon: &str) -> Option<crate::Icon> {
    ["image-data", "image_data", "icon_data"]
        .iter()
        .find_map(|k| hints.get(*k).and_then(|v| icon::from_image_data(v)))
        .or_else(|| {
            ["image-path", "image_path"]
                .iter()
                .find_map(|k| hints.get(*k).and_then(|v| string(v)))
                .and_then(|p| icon::lookup(&p, None))
        })
        .or_else(|| icon::lookup(app_icon, None))
}

/// Tells the sender that the bar closed the notification.
pub(crate) async fn close(conn: &Connection, id: u32, reason: CloseReason) -> zbus::Result<()> {
    let reason: u32 = match reason {
        CloseReason::Expired => 1,
        CloseReason::Dismissed => 2,
    };
    conn.emit_signal(
        None::<BusName<'_>>,
        PATH,
        NAME,
        "NotificationClosed",
        &(id, reason),
    )
    .await
}

/// Tells the sender that an action was chosen, then closes the notification.
pub(crate) async fn invoke(conn: &Connection, id: u32, key: &str) -> zbus::Result<()> {
    conn.emit_signal(None::<BusName<'_>>, PATH, NAME, "ActionInvoked", &(id, key))
        .await?;
    close(conn, id, CloseReason::Dismissed).await
}
