mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::{Bus, owner, wait};
use futures_util::StreamExt;
use lokibar_dbus::{Action, CloseReason, Event, Timeout, Urgency};
use zbus::fdo::{DBusProxy, RequestNameFlags};
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Variant};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

fn notify(conn: &Connection, actions: &[&str], hints: HashMap<&str, Variant<'_>>) -> u32 {
    let reply = zbus::block_on(conn.call_method(
        Some(NAME),
        PATH,
        Some(NAME),
        "Notify",
        &("app", 0u32, "", "Hello", "World", actions, hints, 1500i32),
    ))
    .expect("notify");
    reply.body().deserialize().expect("id")
}

fn signals(conn: &Connection) -> MessageStream {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(NAME)
        .build()
        .expect("rule");
    zbus::block_on(MessageStream::for_match_rule(rule, conn, None)).expect("stream")
}

fn next_signal(stream: &mut MessageStream) -> (String, u32, OwnedVariant) {
    let msg = zbus::block_on(stream.next()).expect("end").expect("msg");
    let member = msg.header().member().expect("member").to_string();
    let (id, arg): (u32, OwnedVariant) = match member.as_str() {
        "ActionInvoked" => {
            let (id, key): (u32, String) = msg.body().deserialize().expect("body");
            (id, Variant::from(key).try_into_owned().expect("owned"))
        }
        _ => {
            let (id, reason): (u32, u32) = msg.body().deserialize().expect("body");
            (id, Variant::from(reason).try_into_owned().expect("owned"))
        }
    };
    (member, id, arg)
}

#[test]
fn serves_notifications_and_actions() {
    let bus = Bus::start();
    let (handle, rx) = bus.spawn();
    wait(&rx, |e| {
        matches!(e, Event::NotificationServer(true)).then_some(())
    });

    let client = bus.connect();
    let mut stream = signals(&client);
    // 2x1 RGB image with a padded row stride.
    let image = Variant::from((
        2i32,
        1i32,
        8i32,
        false,
        8i32,
        3i32,
        vec![1u8, 2, 3, 4, 5, 6, 0, 0],
    ));
    let hints = HashMap::from([("image-data", image), ("urgency", Variant::U8(2))]);
    let id = notify(&client, &["default", "Open"], hints);

    let n = wait(&rx, |e| match e {
        Event::Notification(n) => Some(n),
        _ => None,
    });
    assert_eq!(n.id, id);
    assert_eq!(
        (n.app_name.as_str(), n.summary.as_str(), n.body.as_str()),
        ("app", "Hello", "World")
    );
    assert_eq!(n.timeout, Timeout::After(Duration::from_millis(1500)));
    assert_eq!(n.urgency, Urgency::Critical);
    assert_eq!(
        n.actions,
        vec![Action {
            key: "default".into(),
            label: "Open".into()
        }]
    );
    let icon = n.icon.expect("icon");
    assert_eq!((icon.width, icon.height), (2, 1));
    assert_eq!(&*icon.rgba, &[1, 2, 3, 255, 4, 5, 6, 255]);

    handle.invoke_notification(id, "default");
    let (member, got, key) = next_signal(&mut stream);
    assert_eq!((member.as_str(), got), ("ActionInvoked", id));
    assert_eq!(String::try_from(&*key).expect("key"), "default");
    let (member, _, reason) = next_signal(&mut stream);
    assert_eq!(member, "NotificationClosed");
    assert_eq!(u32::try_from(&*reason).expect("reason"), 2);

    handle.close_notification(id, CloseReason::Expired);
    let (_, _, reason) = next_signal(&mut stream);
    assert_eq!(u32::try_from(&*reason).expect("reason"), 1);

    zbus::block_on(client.call_method(Some(NAME), PATH, Some(NAME), "CloseNotification", &id))
        .expect("close");
    let closed = wait(&rx, |e| match e {
        Event::NotificationClosed(i) => Some(i),
        _ => None,
    });
    assert_eq!(closed, id);
    let (_, _, reason) = next_signal(&mut stream);
    assert_eq!(u32::try_from(&*reason).expect("reason"), 3);
}

#[test]
fn leaves_running_daemon_alone() {
    let bus = Bus::start();
    let other = bus.connect();
    let dbus = zbus::block_on(DBusProxy::new(&other)).expect("proxy");
    zbus::block_on(dbus.request_name(NAME.try_into().expect("name"), RequestNameFlags::empty()))
        .expect("request");
    let other_id = other.unique_name().expect("unique").to_string();

    let (_handle, rx) = bus.spawn();
    wait(&rx, |e| {
        matches!(e, Event::NotificationServer(false)).then_some(())
    });
    assert_eq!(owner(&other, NAME).as_deref(), Some(other_id.as_str()));

    zbus::block_on(dbus.release_name(NAME.try_into().expect("name"))).expect("release");
    wait(&rx, |e| {
        matches!(e, Event::NotificationServer(true)).then_some(())
    });
}
