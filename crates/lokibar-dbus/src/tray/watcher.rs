//! Our own `org.kde.StatusNotifierWatcher`, used when no other watcher runs.

use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, interface};

pub(crate) const NAME: &str = "org.kde.StatusNotifierWatcher";
pub(crate) const PATH: &str = "/StatusNotifierWatcher";

#[derive(Default)]
pub(crate) struct Watcher {
    items: Vec<String>,
    hosts: Vec<String>,
}

/// Turns what an item registered with into `bus/path`.
///
/// Items may pass a bus name (path defaults to `/StatusNotifierItem`) or only an object path, in
/// which case the bus is the caller.
pub(crate) fn address(service: &str, sender: &str) -> String {
    match service.find('/') {
        Some(0) => format!("{sender}{service}"),
        Some(_) => service.to_owned(),
        None => format!("{service}/StatusNotifierItem"),
    }
}

/// Splits an address into bus name and object path.
pub(crate) fn split(address: &str) -> (&str, &str) {
    match address.find('/') {
        Some(i) => address.split_at(i),
        None => (address, "/StatusNotifierItem"),
    }
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &mut self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.as_str()).unwrap_or_default();
        let address = address(service, sender);
        if !self.items.contains(&address) {
            self.items.push(address.clone());
            Self::status_notifier_item_registered(&emitter, &address).await?;
            self.registered_status_notifier_items_changed(&emitter)
                .await?;
        }
        Ok(())
    }

    async fn register_status_notifier_host(
        &mut self,
        service: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        if !self.hosts.contains(&service) {
            self.hosts.push(service);
            Self::status_notifier_host_registered(&emitter).await?;
        }
        Ok(())
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        !self.hosts.is_empty()
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Drops items and hosts whose bus name went away and announces the removed items.
pub(crate) async fn forget(conn: &Connection, name: &str) -> zbus::Result<()> {
    let iface = conn.object_server().interface::<_, Watcher>(PATH).await?;
    let mut watcher = iface.get_mut().await;
    watcher.hosts.retain(|h| h != name);
    let (gone, kept) = watcher.items.drain(..).partition(|a| split(a).0 == name);
    watcher.items = kept;
    let gone: Vec<String> = gone;
    if gone.is_empty() {
        return Ok(());
    }
    let emitter = iface.signal_emitter();
    for address in &gone {
        Watcher::status_notifier_item_unregistered(emitter, address).await?;
    }
    watcher
        .registered_status_notifier_items_changed(emitter)
        .await
}
