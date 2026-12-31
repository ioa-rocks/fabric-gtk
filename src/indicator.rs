//! GTK-free menu model. The desktop hosts the menu over the session bus.
use crate::{
    diagnostics::Service,
    monitor::{Event, Health, Refresh, Snapshot, problem},
    panel::Page,
};
use async_channel::Sender;
use ksni::{MenuItem, TrayMethods, menu::StandardItem};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::watch;

#[derive(Clone, Default, PartialEq)]
pub struct Menu {
    health: Health,
    title: String,
    buckets: Vec<(String, String)>,
    vault: String,
}

impl From<&Snapshot> for Menu {
    fn from(s: &Snapshot) -> Self {
        let health = s.health();
        let title = match s.online() {
            Some(n) => format!("{}  ·  {}", n.name, health.label()),
            None => format!("Fabric  ·  {}", health.label()),
        };
        let mut menu = Self {
            health,
            title,
            ..Self::default()
        };
        if s.disabled(Service::Vault) {
            menu.vault = "Vault disabled".into();
            return menu;
        }
        menu.vault = match &s.buckets {
            None => "Checking Vault…".into(),
            Some(Err(_)) => "Vault unavailable".into(),
            Some(Ok(items)) => {
                for b in items.iter().take(8) {
                    let detail = if let Some(issue) = problem(b) {
                        issue.to_owned()
                    } else if s.downloads(b) {
                        "Downloading".into()
                    } else {
                        format!("{}/{} local", b.held, b.files)
                    };
                    menu.buckets
                        .push((b.id.clone(), format!("{}  ·  {detail}", b.name)));
                }
                format!("All buckets ({})", items.len())
            }
        };
        menu
    }
}

struct Indicator {
    model: Menu,
    events: Sender<Event>,
    refresh: Refresh,
    online: AtomicBool,
}

impl Indicator {
    fn item(label: &str, page: Page) -> MenuItem<Self> {
        StandardItem {
            label: label.replace('_', "__"),
            activate: Box::new(move |this: &mut Self| {
                let _ = this.events.try_send(Event::Open(
                    page.clone(),
                    ksni::current_xdg_activation_token(),
                ));
            }),
            ..Default::default()
        }
        .into()
    }
    fn host(&self, present: bool) {
        self.online.store(present, Ordering::Relaxed);
        let _ = self.events.try_send(Event::Host(present));
    }
}

impl ksni::Tray for Indicator {
    const MENU_ON_ACTIVATE: bool = true;
    fn id(&self) -> String {
        "fabric-gtk".into()
    }
    fn title(&self) -> String {
        self.model.title.clone()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [22, 44].map(|size| icon(self.model.health, size)).into()
    }
    fn menu_about_to_show(&mut self) {
        self.refresh.now();
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut items = vec![
            Self::item(&self.model.title, Page::Overview),
            MenuItem::Separator,
        ];
        for (id, label) in &self.model.buckets {
            items.push(Self::item(label, Page::Bucket(id.clone())));
        }
        items.extend([
            Self::item(&self.model.vault, Page::Vault),
            MenuItem::Separator,
            Self::item("Open Fabric", Page::Overview),
            Self::item("Identities", Page::Identities),
            Self::item("Services", Page::Services),
            Self::item("Diagnostics", Page::Diagnostics),
            Self::item("Preferences", Page::Preferences),
            StandardItem {
                label: "Quit Fabric Desktop".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.events.try_send(Event::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]);
        items
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        self.host(false);
        true
    }
    fn watcher_online(&self) {
        self.host(true);
    }
}

pub async fn serve(events: Sender<Event>, refresh: Refresh, mut menu: watch::Receiver<Menu>) {
    let tray = Indicator {
        model: menu.borrow_and_update().clone(),
        events: events.clone(),
        refresh,
        online: AtomicBool::new(true),
    };
    // A host can start later in the login sequence. ksni reports a missing
    // watcher through watcher_offline during registration and retries on D-Bus.
    match tray.assume_sni_available(true).spawn().await {
        Ok(handle) => {
            handle
                .update(|tray| {
                    if tray.online.load(Ordering::Relaxed) {
                        tray.host(true);
                    }
                })
                .await;
            while menu.changed().await.is_ok() {
                let model = menu.borrow_and_update().clone();
                if handle
                    .update(move |tray| tray.model = model)
                    .await
                    .is_none()
                {
                    break;
                }
            }
        }
        Err(e) => {
            eprintln!("Panel indicator unavailable: {e}");
        }
    }
    let _ = events.send(Event::Host(false)).await;
}

// A three-node mark with a colored lower-right node. SNI takes ARGB bytes.
fn icon(health: Health, size: i32) -> ksni::Icon {
    use gtk::cairo::{Context, Format, ImageSurface};
    let mut surface = ImageSurface::create(Format::ARgb32, size, size).unwrap();
    let c = Context::new(&surface).unwrap();
    c.scale(size as f64 / 22., size as f64 / 22.);
    c.set_source_rgb(0.94, 0.98, 1.);
    c.set_line_width(2.);
    c.move_to(5., 16.);
    c.line_to(10., 5.);
    c.line_to(16., 16.);
    c.close_path();
    c.stroke().unwrap();
    for (x, y) in [(5., 16.), (10., 5.)] {
        c.arc(x, y, 3.2, 0., std::f64::consts::TAU);
        c.fill().unwrap();
    }
    let (r, g, b) = match health {
        Health::Checking | Health::Alone => (0.65, 0.69, 0.75),
        Health::Connected => (0.23, 0.91, 0.63),
        Health::Downloading => (0.31, 0.73, 1.),
        Health::Offline => (1., 0.37, 0.37),
        Health::Attention => (1., 0.74, 0.16),
    };
    c.set_source_rgb(r, g, b);
    c.arc(16., 16., 4.5, 0., std::f64::consts::TAU);
    c.fill().unwrap();
    drop(c);
    let mut data = surface.data().unwrap().to_vec();
    for px in data.chunks_exact_mut(4) {
        let argb = u32::from_ne_bytes(px.try_into().unwrap()).to_be_bytes();
        px.copy_from_slice(&argb);
    }
    ksni::Icon {
        width: size,
        height: size,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    #[test]
    fn local_coverage_is_independent_of_activity_and_health() {
        let mut data = Snapshot::default();
        assert_eq!(data.health(), Health::Checking);
        data.node = Some(Ok(from_value(json!({
            "local":"desk", "circle":"personal", "agent":"fabric-rs", "nat":"unknown",
            "overlay":false,"dns":false,"queue_host":false,"relay":false,"listed":false,
            "vault":true,"members":[]
        }))
        .unwrap()));
        data.buckets = Some(Ok(from_value(json!([{
            "id":"photos","name":"Photography","files":5,"held":2,"objects":5,"sub":"full"
        }]))
        .unwrap()));
        assert_eq!(data.health(), Health::Alone);
        assert_eq!(Menu::from(&data).buckets[0].1, "Photography  ·  2/5 local");

        data.node
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .downloads
            .push("photos".into());
        assert_eq!(data.health(), Health::Downloading);
        assert_eq!(
            Menu::from(&data).buckets[0].1,
            "Photography  ·  Downloading"
        );
        data.buckets.as_mut().unwrap().as_mut().unwrap()[0].conflicts = 1;
        assert_eq!(data.health(), Health::Attention);
        assert_eq!(Menu::from(&data).buckets[0].1, "Photography  ·  Conflicts");
        data.node = Some(Err("disconnected".into()));
        assert_eq!(data.health(), Health::Offline);
    }
}
