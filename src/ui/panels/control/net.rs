//! Programs, the paths out, and the wires between them.

use super::super::Ctx;
use crate::sys::data::net::Route;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::{Action, NetAction};

const ROWS: usize = 8;
const APP: f32 = 210.0;
const PATH: f32 = 180.0;

fn title(route: Route) -> &'static str {
    match route {
        Route::Direct => "Авто",
        Route::Wired => "Кабель",
        Route::Usb => "Телефон",
        Route::Vpn => "VPN",
    }
}

/// Predictable names of USB network cards carry a `u` port number.
fn usb(name: &str) -> bool {
    name.starts_with("usb") || (name.starts_with("en") && name.contains('u'))
}

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx {
        theme, model, area, ..
    } = *ctx;
    let net = &model.net;
    let color = theme.foreground;
    let rules = !net.backend.is_empty();
    let path_x = area.x + 320.0;

    let paths: Vec<(Route, Area)> = Route::ALL
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            (
                r,
                Area::new(path_x, area.y + 4.0 + i as f32 * 78.0, PATH, 62.0),
            )
        })
        .collect();
    let apps: Vec<Area> = (0..net.apps.len().min(ROWS))
        .map(|i| Area::new(area.x, area.y + 4.0 + i as f32 * 48.0, APP, 40.0))
        .collect();
    // Wires first, so the nodes sit on top of their ends.
    for (i, node) in apps.iter().enumerate() {
        let app = &net.apps[i];
        let Some((_, to)) = paths.iter().find(|(r, _)| *r == app.route) else {
            continue;
        };
        let from = (node.x + node.w, node.y + node.h / 2.0);
        let end = (to.x, to.y + to.h / 2.0);
        let on = model.picked == Some(i);
        let (tint, alpha, width) = if on {
            (theme.accent, 255, 3.0)
        } else {
            (color, 55, 1.6)
        };
        canvas.wire(from, end, width, tint, ctx.fade(alpha));
    }
    for (i, node) in apps.iter().enumerate() {
        let app = &net.apps[i];
        let (tint, alpha) = ctx.tint(model.picked == Some(i));
        canvas.rect(*node, 12.0, tint, ctx.fade(alpha));
        let mid = node.y + node.h / 2.0;
        let icon = Area::new(node.x + 10.0, mid - 11.0, 22.0, 22.0);
        if !canvas.app_icon(&app.name.to_lowercase(), icon, ctx.alpha) {
            canvas.rect(icon, 11.0, theme.accent, ctx.fade(90));
        }
        let name = canvas.text.fit(&app.name, 13.0, node.w - 80.0);
        ctx.label(canvas, &name, 13.0, node.x + 40.0, mid, 255);
        let count = app.connections.to_string();
        let width = canvas.text.width(&count, 11.0);
        ctx.label(
            canvas,
            &count,
            11.0,
            node.x + node.w - width - 10.0,
            mid,
            130,
        );
        regions.push((*node, Action::Net(NetAction::Pick(i))));
    }
    if apps.is_empty() {
        ctx.label(
            canvas,
            "Никто не в сети",
            13.0,
            area.x + 4.0,
            area.y + 50.0,
            130,
        );
    }

    for (route, node) in &paths {
        let ready = match route {
            Route::Direct => !net.uplinks.is_empty(),
            Route::Wired => net.uplinks.iter().any(|u| u.starts_with("en") && !usb(u)),
            Route::Usb => net
                .uplinks
                .iter()
                .any(|u| u.starts_with("usb") || u.contains('u')),
            Route::Vpn => net.warp || net.throne,
        };
        canvas.rect(*node, 16.0, color, ctx.fade(if ready { 34 } else { 14 }));
        let dot = Area::new(node.x + 14.0, node.y + 18.0, 8.0, 8.0);
        let (tint, alpha) = if ready {
            (theme.accent, 255)
        } else {
            (color, 60)
        };
        canvas.rect(dot, 4.0, tint, ctx.fade(alpha));
        ctx.label(
            canvas,
            title(*route),
            14.0,
            node.x + 30.0,
            node.y + 22.0,
            255,
        );
        let link = |usb_port: bool| {
            let found = net
                .uplinks
                .iter()
                .find(|u| usb(u) == usb_port && !u.starts_with("tun"));
            found.map_or_else(|| "не подключён".to_owned(), Clone::clone)
        };
        let note = match route {
            Route::Direct => net.uplinks.join(", "),
            Route::Wired => link(false),
            Route::Usb => link(true),
            Route::Vpn if rules => net.backend.to_uppercase(),
            Route::Vpn => "выключен".to_owned(),
        };
        let note = canvas.text.fit(&note, 11.0, node.w - 36.0);
        ctx.label(canvas, &note, 11.0, node.x + 30.0, node.y + 44.0, 140);
        regions.push((*node, Action::Net(NetAction::Move(*route))));
    }

    let x = path_x + PATH + 20.0;
    let width = area.x + area.w - x;
    let vpn = Area::new(x, area.y + 4.0, width, 250.0);
    ctx.card(canvas, vpn);
    ctx.label(canvas, "VPN", 14.0, x + 14.0, vpn.y + 22.0, 255);
    let row = |i: f32| Area::new(x + 12.0, vpn.y + 44.0 + i * 40.0, width - 24.0, 32.0);
    for (i, (name, id)) in [("WARP", "warp"), ("Throne", "throne")]
        .into_iter()
        .enumerate()
    {
        let action = Action::Net(NetAction::Backend(id));
        ctx.pill(
            canvas,
            row(i as f32),
            name,
            net.backend == id,
            action,
            regions,
        );
    }
    let warp = if net.warp {
        "Отключить WARP"
    } else {
        "Подключить WARP"
    };
    let action = Action::Net(NetAction::Warp);
    ctx.pill(canvas, row(2.4), warp, net.warp, action, regions);
    let throne = if net.throne {
        "Throne подключён"
    } else {
        "Открыть Throne"
    };
    let action = Action::Net(NetAction::Throne);
    ctx.pill(canvas, row(3.4), throne, net.throne, action, regions);
}
