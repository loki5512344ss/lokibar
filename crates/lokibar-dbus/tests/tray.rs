mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use common::{Bus, owner, until, wait};
use lokibar_dbus::{Event, MenuItem, Toggle, TrayItem, TrayStatus};
use zbus::{Connection, OwnedVariant, Variant, interface};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

struct Item {
    pixmap: bool,
    theme: String,
    calls: Sender<String>,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, x: i32, y: i32) {
        self.calls.send(format!("activate {x} {y}")).expect("send");
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        "test-item"
    }

    #[zbus(property)]
    fn title(&self) -> &str {
        "Test"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "NeedsAttention"
    }

    #[zbus(property)]
    fn icon_name(&self) -> &str {
        "lokibar-test"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &str {
        &self.theme
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        match self.pixmap {
            // One opaque red pixel and one half transparent blue pixel, ARGB.
            true => vec![
                (1, 1, vec![9; 4]),
                (2, 1, vec![255, 255, 0, 0, 128, 0, 0, 255]),
            ],
            false => Vec::new(),
        }
    }

    #[zbus(property)]
    fn menu(&self) -> zbus::OwnedObjectPath {
        zbus::OwnedObjectPath::try_from("/Menu").expect("path")
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
}

struct Menu {
    calls: Sender<String>,
}

type Node = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

fn node(id: i32, props: &[(&str, Variant<'static>)], children: Vec<OwnedVariant>) -> Node {
    let props = props
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.try_to_owned().expect("owned")))
        .collect();
    (id, props, children)
}

fn wrap(n: Node) -> OwnedVariant {
    Variant::from(n).try_into_owned().expect("owned")
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn get_layout(&self, _parent: i32, _depth: i32, _props: Vec<String>) -> (u32, Node) {
        let open = node(1, &[("label", Variant::from("_Open"))], vec![]);
        let sep = node(2, &[("type", Variant::from("separator"))], vec![]);
        let hidden = node(
            3,
            &[
                ("label", Variant::from("x")),
                ("visible", Variant::Bool(false)),
            ],
            vec![],
        );
        let check = node(
            4,
            &[
                ("label", Variant::from("Mute")),
                ("toggle-type", Variant::from("checkmark")),
                ("toggle-state", Variant::I32(1)),
                ("enabled", Variant::Bool(false)),
            ],
            vec![],
        );
        let root = node(
            0,
            &[],
            [open, sep, hidden, check].into_iter().map(wrap).collect(),
        );
        (7, root)
    }

    fn event(&self, id: i32, event: &str, _data: zbus::OwnedVariant, _time: u32) {
        self.calls.send(format!("{event} {id}")).expect("send");
    }
}

fn serve_item(bus: &Bus, item: Item) -> (Connection, Receiver<String>) {
    let (tx, rx) = mpsc::channel();
    let menu = Menu { calls: tx.clone() };
    let item = Item { calls: tx, ..item };
    let conn = zbus::block_on(
        zbus::connection::Builder::address(bus.address.as_str())
            .serve_at("/StatusNotifierItem", item)
            .serve_at("/Menu", menu)
            .build(),
    )
    .expect("item");
    (conn, rx)
}

fn register(conn: &Connection, service: &str) {
    until(|| owner(conn, WATCHER).is_some());
    zbus::block_on(conn.call_method(
        Some(WATCHER),
        "/StatusNotifierWatcher",
        Some(WATCHER),
        "RegisterStatusNotifierItem",
        &service,
    ))
    .expect("register");
}

fn next_item(rx: &Receiver<Event>) -> TrayItem {
    wait(rx, |e| match e {
        Event::TrayItem(i) => Some(i),
        _ => None,
    })
}

#[test]
fn own_watcher_items_menus_and_removal() {
    let bus = Bus::start();
    let (handle, rx) = bus.spawn();
    let (conn, calls) = serve_item(
        &bus,
        Item {
            pixmap: true,
            theme: String::new(),
            calls: mpsc::channel().0,
        },
    );
    // Register by object path only, as libappindicator does.
    register(&conn, "/StatusNotifierItem");

    let item = next_item(&rx);
    let unique = conn.unique_name().expect("unique").to_string();
    assert_eq!(item.address, format!("{unique}/StatusNotifierItem"));
    assert_eq!(
        (item.id.as_str(), item.title.as_str()),
        ("test-item", "Test")
    );
    assert_eq!(item.status, TrayStatus::NeedsAttention);
    assert!(item.has_menu && !item.item_is_menu);
    let icon = item.icon.expect("icon");
    assert_eq!((icon.width, icon.height), (2, 1));
    assert_eq!(&*icon.rgba, &[255, 0, 0, 255, 0, 0, 255, 128]);

    handle.tray_activate(&item.address, 10, 20);
    assert_eq!(
        calls
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("call"),
        "activate 10 20"
    );

    handle.tray_menu(&item.address);
    let items = wait(&rx, |e| match e {
        Event::TrayMenu { items, .. } => Some(items),
        _ => None,
    });
    let entry = |id, label: &str, separator, enabled, toggle| MenuItem {
        id,
        label: label.into(),
        separator,
        enabled,
        toggle,
        children: vec![],
    };
    assert_eq!(
        items,
        vec![
            entry(1, "Open", false, true, Toggle::None),
            entry(2, "", true, true, Toggle::None),
            entry(4, "Mute", false, false, Toggle::Check(true)),
        ]
    );
    handle.tray_menu_click(&item.address, 1);
    assert_eq!(
        calls
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("call"),
        "clicked 1"
    );

    drop(conn);
    let gone = wait(&rx, |e| match e {
        Event::TrayItemRemoved(a) => Some(a),
        _ => None,
    });
    assert_eq!(gone, item.address);
}

struct ForeignWatcher {
    items: Vec<String>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl ForeignWatcher {
    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.clone()
    }
}

fn write_png(dir: &PathBuf) {
    std::fs::create_dir_all(dir).expect("dir");
    let file = std::fs::File::create(dir.join("lokibar-test.png")).expect("file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 1, 1);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("header");
    w.write_image_data(&[10, 20, 30]).expect("data");
}

#[test]
fn uses_running_watcher_and_theme_icon() {
    let bus = Bus::start();
    let dir = std::env::temp_dir().join(format!("lokibar-dbus-test-{}", std::process::id()));
    write_png(&dir);
    let theme = dir.to_string_lossy().into_owned();
    let (item_conn, _calls) = serve_item(
        &bus,
        Item {
            pixmap: false,
            theme,
            calls: mpsc::channel().0,
        },
    );
    let address = format!(
        "{}/StatusNotifierItem",
        item_conn.unique_name().expect("unique")
    );

    let watcher = zbus::block_on(
        zbus::connection::Builder::address(bus.address.as_str())
            .name(WATCHER)
            .serve_at(
                "/StatusNotifierWatcher",
                ForeignWatcher {
                    items: vec![address.clone()],
                },
            )
            .build(),
    )
    .expect("watcher");
    let watcher_id = watcher.unique_name().expect("unique").to_string();

    let (_handle, rx) = bus.spawn();
    let item = next_item(&rx);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(item.address, address);
    let icon = item.icon.expect("icon");
    assert_eq!(&*icon.rgba, &[10, 20, 30, 255]);
    assert_eq!(
        owner(&watcher, WATCHER).as_deref(),
        Some(watcher_id.as_str())
    );
}
