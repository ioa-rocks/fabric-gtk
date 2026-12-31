mod access;
mod diagnostics;
mod identities;
pub(crate) use identities::IdentitySession;
mod services;
pub(crate) use diagnostics::DiagnosticsView;
mod artwork;
mod astral;
mod network;
mod vault;
pub use artwork::mark;

use crate::{
    diagnostics::Service,
    login,
    monitor::{Event, Health, Reply},
    panel::{Page, Panel},
};
use adw::prelude::*;
use gtk::{
    Align, Box,
    Orientation::{Horizontal, Vertical},
};

pub fn tone(health: Health) -> &'static str {
    match health {
        Health::Checking | Health::Alone => "dim-label",
        Health::Offline => "error",
        Health::Attention => "warning",
        Health::Downloading => "accent",
        Health::Connected => "success",
    }
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    if !class.is_empty() {
        l.add_css_class(class);
    }
    l
}

fn link(p: &Panel, title: &str, page: Page) -> gtk::Button {
    let btn = gtk::Button::builder()
        .label(title)
        .css_classes(["flat", "accent"])
        .build();
    let tx = p.events.clone();
    btn.connect_clicked(move |_| {
        let _ = tx.try_send(Event::Open(page.clone(), None));
    });
    btn
}

fn section(body: &Box, title: &str, action: Option<gtk::Button>) -> Box {
    let header = Box::new(Horizontal, 6);
    header.add_css_class("section");
    let name = label(title, "title-4");
    name.set_hexpand(true);
    header.append(&name);
    if let Some(button) = action {
        header.append(&button);
    }
    body.append(&header);
    let group = Box::new(Vertical, 0);
    group.add_css_class("card");
    group.set_overflow(gtk::Overflow::Hidden);
    body.append(&group);
    group
}

fn append(group: &Box, row: &impl IsA<gtk::Widget>) {
    if group.first_child().is_some() {
        group.append(&gtk::Separator::new(Horizontal));
    }
    group.append(row);
}

fn entry(icon: &str, name: &str, detail: &str) -> Box {
    let row = Box::new(Horizontal, 14);
    row.add_css_class("entry-row");
    if !icon.is_empty() {
        let image = gtk::Image::from_icon_name(icon);
        image.add_css_class("emblem");
        image.set_valign(Align::Center);
        image.set_pixel_size(18);
        row.append(&image);
    }
    let lines = Box::new(Vertical, 3);
    lines.set_hexpand(true);
    let title = label(name, "heading");
    title.set_tooltip_text(Some(name));
    lines.append(&title);
    if !detail.is_empty() {
        let sub = label(detail, "caption");
        sub.add_css_class("dim-label");
        sub.set_tooltip_text(Some(detail));
        lines.append(&sub);
    }
    row.append(&lines);
    row
}

fn fact(group: &Box, name: &str, value: impl ToString) {
    let row = Box::new(Horizontal, 16);
    row.add_css_class("fact");
    row.append(&gtk::Label::new(Some(name)));
    let text = value.to_string();
    let v = label(if text.is_empty() { "—" } else { &text }, "dim-label");
    v.set_hexpand(true);
    v.set_xalign(1.);
    v.set_selectable(true);
    v.set_focusable(false);
    v.set_tooltip_text(Some(&text));
    row.append(&v);
    append(group, &row);
}

fn badge(row: &Box, title: &str, color: &str) {
    let l = label(title, color);
    l.set_valign(Align::Center);
    l.add_css_class("badge");
    row.append(&l);
}

fn unavailable(p: &Panel, body: &Box, name: &str, reason: &str) {
    let row = entry(
        "dialog-warning-symbolic",
        &format!("{name} unavailable"),
        reason,
    );
    let retry = gtk::Button::builder()
        .label("Retry")
        .valign(Align::Center)
        .build();
    let trigger = p.refresh.clone();
    retry.connect_clicked(move |_| trigger.now());
    row.append(&retry);
    append(body, &row);
}

fn service<'a, T>(
    p: &Panel,
    body: &Box,
    kind: Service,
    reply: &'a Option<Reply<T>>,
) -> Option<&'a T> {
    let name = kind.name();
    if p.data.disabled(kind) {
        append(
            body,
            &entry(
                "system-shutdown-symbolic",
                &format!("{name} disabled"),
                "Off for this circle",
            ),
        );
        return None;
    }
    match reply {
        None => append(
            body,
            &entry("content-loading-symbolic", &format!("Checking {name}…"), ""),
        ),
        Some(Err(e)) => unavailable(p, body, name, e),
        Some(Ok(value)) => return Some(value),
    }
    None
}

pub fn render(p: &Panel, body: &Box) {
    match &p.page {
        Page::Identities => {
            let book = Box::new(Vertical, 0);
            body.append(&book);
            p.identities.show_for(&book, Some(p.client.workspace()));
            access::show(p, body, None);
        }
        Page::Access(scope) => {
            body.append(&link(p, "All identities", Page::Identities));
            access::show(p, body, Some(scope.clone()));
        }
        Page::Services => services::show(p, body),
        Page::Preferences => preferences(p, body),
        Page::Astral => astral::show(p, body),
        Page::Vault => vault::list(p, body, false),
        Page::Bucket(id) => vault::detail(p, body, id),
        _ => network::show(p, body),
    }
}

fn preferences(p: &Panel, body: &Box) {
    let desktop = section(body, "Desktop", None);
    let row = entry(
        "system-run-symbolic",
        "Start at login",
        "Start the desktop app in the background",
    );
    let path = login::path();
    let toggle = gtk::Switch::builder()
        .active(path.exists())
        .valign(Align::Center)
        .build();
    if std::env::var_os("FABRIC_DEMO").is_some() {
        toggle.set_sensitive(false);
        toggle.set_tooltip_text(Some("Unavailable in a temporary demo"));
    }
    let client = p.client.clone();
    let overlay = p.overlay.downgrade();
    toggle.connect_state_set(move |_, enabled| {
        if let Err(e) = login::set(&path, &client, enabled) {
            if let Some(overlay) = overlay.upgrade() {
                overlay.add_toast(adw::Toast::new(&e.to_string()));
            }
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    row.append(&toggle);
    append(&desktop, &row);
    let tip = if p.host {
        "Closing the window keeps Fabric in the panel"
    } else {
        "Enable an AppIndicator host to use the panel menu"
    };
    append(
        &desktop,
        &entry("preferences-system-symbolic", "Panel indicator", tip),
    );
    let group = section(body, "Local services", None);
    fact(&group, "Workspace", p.client.workspace().display());
    let btn = gtk::Button::builder()
        .label("Quit Fabric Desktop")
        .halign(Align::Start)
        .margin_top(24)
        .action_name("app.quit")
        .build();
    body.append(&btn);
}
