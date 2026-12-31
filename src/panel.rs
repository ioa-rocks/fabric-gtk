use crate::{
    diagnostics::{Diagnostics, Service},
    indicator::Menu,
    monitor::{self, Event, Refresh, Snapshot},
    services::{Services, Update},
    views,
};
use adw::prelude::*;
use async_channel::Sender;
use fabric_client::Client;
use gtk::{
    Align,
    Orientation::{Horizontal, Vertical},
    glib,
};
use tokio::sync::watch;

#[derive(Clone, PartialEq)]
pub enum Page {
    Overview,
    Devices,
    Circles,
    Identities,
    Access(String),
    Vault,
    Bucket(String),
    Astral,
    Services,
    Diagnostics,
    Preferences,
}

const NAV: [(Page, &str, &str); 9] = [
    (Page::Overview, "Overview", "view-grid-symbolic"),
    (Page::Devices, "Devices", "computer-symbolic"),
    (Page::Circles, "Circles", "system-users-symbolic"),
    (Page::Identities, "Identities", "avatar-default-symbolic"),
    (Page::Vault, "Vault", "folder-symbolic"),
    (Page::Services, "Services", "system-run-symbolic"),
    (Page::Astral, "Astral", "network-server-symbolic"),
    (
        Page::Diagnostics,
        "Diagnostics",
        "document-open-recent-symbolic",
    ),
    (
        Page::Preferences,
        "Preferences",
        "preferences-system-symbolic",
    ),
];

pub struct Panel {
    pub client: Client,
    pub events: Sender<Event>,
    pub refresh: Refresh,
    pub data: Snapshot,
    pub page: Page,
    pub diagnostics: Diagnostics,
    pub services: Services,
    pub identities: views::IdentitySession,
    inspector: Option<views::DiagnosticsView>,
    pub host: bool,
    pub overlay: adw::ToastOverlay,
    window: adw::ApplicationWindow,
    buttons: Vec<gtk::Button>,
    title: gtk::Label,
    status: gtk::Label,
    back: gtk::Button,
    scroll: gtk::ScrolledWindow,
}

pub fn start(app: &adw::Application, client: Client) {
    let (events, receiver) = async_channel::unbounded();
    let (menu, updates) = watch::channel(Menu::from(&Snapshot::default()));
    let refresh = monitor::start(client.clone(), events.clone(), updates);
    let action = gtk::gio::SimpleAction::new("diagnostics", None);
    let tx = events.clone();
    action.connect_activate(move |_, _| {
        let _ = tx.try_send(Event::Open(Page::Diagnostics, None));
    });
    app.add_action(&action);
    app.set_accels_for_action("app.diagnostics", &["<primary>d"]);
    let identities = gtk::gio::SimpleAction::new("identities", None);
    let tx = events.clone();
    identities.connect_activate(move |_, _| {
        let _ = tx.try_send(Event::Open(Page::Identities, None));
    });
    app.add_action(&identities);
    app.set_accels_for_action("app.identities", &["<primary>p"]);
    let reload = gtk::gio::SimpleAction::new("refresh", None);
    let trigger = refresh.clone();
    let tx = events.clone();
    reload.connect_activate(move |_, _| {
        trigger.now();
        let _ = tx.try_send(Event::Services(Update::Refresh));
    });
    let action = gtk::gio::SimpleAction::new("services", None);
    let tx = events.clone();
    action.connect_activate(move |_, _| {
        let _ = tx.try_send(Event::Open(Page::Services, None));
    });
    app.add_action(&action);
    app.set_accels_for_action("app.services", &["<primary>j"]);
    let tx = events.clone();
    glib::timeout_add_seconds_local(1, move || {
        if tx.try_send(Event::Services(Update::Tick)).is_err() {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    app.add_action(&reload);
    app.set_accels_for_action("app.refresh", &["<primary>r"]);
    let mut panel = Panel::new(app, client, events, refresh);
    let tx = panel.events.clone();
    panel.window.connect_map(move |_| {
        let _ = tx.try_send(Event::Mapped);
    });
    panel.draw();
    let hold = app.hold();
    glib::MainContext::default().spawn_local(async move {
        let _hold = hold;
        while let Ok(event) = receiver.recv().await {
            match event {
                Event::Services(Update::Refresh)
                    if matches!(panel.page, Page::Identities | Page::Access(_)) =>
                {
                    panel.draw()
                }
                Event::Services(update) => {
                    if let Update::Changed(Err(message)) = &update {
                        panel.overlay.add_toast(adw::Toast::new(message));
                    }
                    let visible = panel.page == Page::Services && panel.window.is_visible();
                    if panel.services.update(
                        update,
                        visible,
                        panel.client.workspace(),
                        &panel.events,
                    ) {
                        panel.draw();
                    }
                }
                Event::Open(page, token) => {
                    panel.page = page;
                    if panel.page == Page::Services {
                        panel.services.update(
                            Update::Refresh,
                            true,
                            panel.client.workspace(),
                            &panel.events,
                        );
                    }
                    // Move keyboard focus off the outgoing page before removing its widgets.
                    for (button, (item, _, _)) in panel.buttons.iter().zip(NAV) {
                        if panel.selected(&item) {
                            button.grab_focus();
                        }
                    }
                    if let Some(token) = token {
                        panel.window.set_startup_id(&token);
                    }
                    panel.scroll.vadjustment().set_value(0.);
                    panel.draw();
                    panel.window.present();
                }
                Event::Mapped => {
                    if panel.page == Page::Services {
                        panel.services.update(
                            Update::Tick,
                            true,
                            panel.client.workspace(),
                            &panel.events,
                        );
                    }
                    panel.draw()
                }
                Event::Quit => {
                    if let Some(app) = panel.window.application() {
                        app.quit();
                    }
                    break;
                }
                Event::Host(available) => {
                    panel.host = available;
                    panel.window.set_hide_on_close(available);
                    if !available {
                        panel.window.present();
                    }
                    if panel.page == Page::Preferences {
                        panel.draw();
                    }
                }
                Event::Filter(filter) => {
                    if let Some(view) = &mut panel.inspector {
                        view.filter(filter, &panel.diagnostics);
                    }
                }
                Event::Pause(paused) => {
                    if let Some(view) = &mut panel.inspector {
                        view.pause(paused, &panel.diagnostics);
                    }
                }
                other => {
                    if panel.apply(other) && panel.window.is_visible() {
                        panel.draw();
                    }
                    let next = Menu::from(&panel.data);
                    menu.send_if_modified(|prev| {
                        if *prev == next {
                            false
                        } else {
                            *prev = next;
                            true
                        }
                    });
                }
            }
        }
    });
}

fn icon_button(icon: &str, tip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tip)
        .css_classes(["flat"])
        .build()
}

impl Panel {
    fn new(
        app: &adw::Application,
        client: Client,
        events: Sender<Event>,
        refresh: Refresh,
    ) -> Self {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Fabric")
            .default_width(962)
            .default_height(694)
            .width_request(720)
            .height_request(460)
            .build();
        let weak = app.downgrade();
        window.connect_close_request(move |w| {
            if !w.hides_on_close()
                && let Some(app) = weak.upgrade()
            {
                app.quit();
            }
            glib::Propagation::Proceed
        });
        let root = gtk::Box::new(Horizontal, 0);
        let side = gtk::Box::new(Vertical, 4);
        side.add_css_class("rail");
        side.set_width_request(196);
        let brand = gtk::Box::new(Horizontal, 10);
        brand.add_css_class("brand");
        brand.append(&views::mark());
        brand.append(&views::label("Fabric", "title-2"));
        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&brand));
        side.append(&handle);
        let mut buttons = Vec::new();
        for (page, name, icon) in NAV {
            if page == Page::Preferences {
                let spacer = gtk::Box::new(Vertical, 0);
                spacer.set_vexpand(true);
                side.append(&spacer);
            }
            let row = gtk::Box::new(Horizontal, 13);
            row.append(&gtk::Image::from_icon_name(icon));
            row.append(&gtk::Label::new(Some(name)));
            let button = gtk::Button::builder()
                .child(&row)
                .css_classes(["flat", "nav"])
                .build();
            let tx = events.clone();
            button.connect_clicked(move |_| {
                let _ = tx.try_send(Event::Open(page.clone(), None));
            });
            side.append(&button);
            buttons.push(button);
        }
        let status = views::label("Checking", "foot");
        side.append(&status);
        root.append(&side);
        root.append(&gtk::Separator::new(Vertical));
        let layout = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        header.set_show_start_title_buttons(false);
        let title = views::label("Overview", "heading");
        header.set_title_widget(Some(&title));
        let back = icon_button("go-previous-symbolic", "All buckets");
        let tx = events.clone();
        back.connect_clicked(move |_| {
            let _ = tx.try_send(Event::Open(Page::Vault, None));
        });
        header.pack_start(&back);
        let menu = gtk::gio::Menu::new();
        menu.append(Some("Diagnostics"), Some("app.diagnostics"));
        menu.append(Some("Quit Fabric Desktop"), Some("app.quit"));
        let more = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main menu")
            .menu_model(&menu)
            .build();
        header.pack_end(&more);
        let reload = icon_button("view-refresh-symbolic", "Refresh services (Ctrl+R)");
        reload.set_action_name(Some("app.refresh"));
        header.pack_end(&reload);
        layout.add_top_bar(&header);
        let scroll = gtk::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        layout.set_content(Some(&scroll));
        root.append(&layout);
        let overlay = adw::ToastOverlay::new();
        overlay.set_child(Some(&root));
        window.set_content(Some(&overlay));
        Self {
            client,
            events,
            refresh,
            data: Snapshot::default(),
            diagnostics: Diagnostics::default(),
            services: Services::default(),
            identities: views::IdentitySession::default(),
            inspector: None,
            page: Page::Overview,
            host: false,
            overlay,
            window,
            buttons,
            title,
            status,
            back,
            scroll,
        }
    }

    // Keep focus and scroll on unrelated service updates.
    fn apply(&mut self, event: Event) -> bool {
        let old = self.data.health();
        let (service, elapsed, redraw) = match event {
            Event::Node(node, elapsed) => {
                let node = *node;
                let should_refresh = match (&self.page, self.data.online(), &node) {
                    (Page::Preferences | Page::Identities | Page::Access(_), _, _) => false,
                    (Page::Services, _, _) => false,
                    (Page::Astral, Some(prev), Ok(next)) => {
                        prev.astral != next.astral
                            || prev
                                .members
                                .iter()
                                .map(|m| (&m.peer, &m.name, m.links.is_empty()))
                                .ne(next
                                    .members
                                    .iter()
                                    .map(|m| (&m.peer, &m.name, m.links.is_empty())))
                    }
                    (Page::Bucket(_) | Page::Vault, Some(prev), Ok(next)) => {
                        prev.downloads != next.downloads || prev.vault != next.vault
                    }
                    _ => self.data.node.as_ref() != Some(&node),
                };
                self.data.node = Some(node);
                (Service::Fabric, elapsed, should_refresh)
            }
            Event::Buckets(items, elapsed) => {
                let changed = self.data.buckets.as_ref() != Some(&items);
                self.data.buckets = Some(items);
                (
                    Service::Vault,
                    elapsed,
                    changed
                        && matches!(
                            self.page,
                            Page::Overview | Page::Vault | Page::Bucket(_) | Page::Services
                        ),
                )
            }
            Event::Astral(astral, elapsed) => {
                let changed = self.data.astral.as_ref() != Some(&astral);
                self.data.astral = Some(astral);
                (
                    Service::Astral,
                    elapsed,
                    changed && matches!(self.page, Page::Astral | Page::Overview),
                )
            }
            _ => unreachable!(),
        };
        if old != self.data.health() {
            self.update_status();
        }
        let previous = self.diagnostics.revision;
        self.diagnostics.record(&self.data, service, elapsed);
        if let Some(view) = &mut self.inspector {
            if self.window.is_visible() {
                view.update(&self.diagnostics);
            }
            return false;
        }
        redraw
            || self.page == Page::Services
                && (old != self.data.health() || previous != self.diagnostics.revision)
    }

    fn update_status(&self) {
        self.status
            .set_label(&format!("●   {}", self.data.health().label()));
        self.status
            .set_css_classes(&["foot", views::tone(self.data.health())]);
    }

    fn selected(&self, page: &Page) -> bool {
        &self.page == page
            || (matches!(self.page, Page::Access(_)) && *page == Page::Identities)
            || (matches!(self.page, Page::Bucket(_)) && *page == Page::Vault)
    }

    fn draw(&mut self) {
        self.update_status();
        let bucket = matches!(self.page, Page::Bucket(_));
        self.back.set_visible(bucket);
        for (button, (page, name, _)) in self.buttons.iter().zip(NAV) {
            if self.selected(&page) {
                button.add_css_class("selected");
                self.title
                    .set_label(if bucket { "Bucket details" } else { name });
            } else {
                button.remove_css_class("selected");
            }
        }
        let body = gtk::Box::new(Vertical, 0);
        body.add_css_class("body");
        body.set_valign(Align::Start);
        self.inspector = if self.page == Page::Diagnostics {
            Some(views::DiagnosticsView::new(self, &body, &self.diagnostics))
        } else {
            views::render(self, &body);
            None
        };
        let clamp = adw::Clamp::builder()
            .maximum_size(840)
            .tightening_threshold(750)
            .child(&body)
            .build();
        self.scroll.set_child(Some(&clamp));
    }
}
