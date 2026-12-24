//! Socket work and StatusNotifier run off the GTK thread. Each service has
//! its own timeout and polling loop so a large Vault cannot stall the mesh.
use crate::{diagnostics::Service, indicator, panel::Page};
use async_channel::Sender;
use fabric_client::{Astral, Bucket, Client, Node};
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub type Reply<T> = Result<T, String>;

#[derive(Default, PartialEq)]
pub struct Snapshot {
    pub node: Option<Reply<Node>>,
    pub buckets: Option<Reply<Vec<Bucket>>>,
    pub astral: Option<Reply<Astral>>,
}

pub enum Event {
    Services(crate::services::Update),
    Node(Box<Reply<Node>>, Duration),
    Buckets(Reply<Vec<Bucket>>, Duration),
    Astral(Reply<Astral>, Duration),
    Filter(Option<Service>),
    Pause(bool),
    Host(bool),
    Mapped,
    Open(Page, Option<String>),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Health {
    #[default]
    Checking,
    Offline,
    Attention,
    Downloading,
    Alone,
    Connected,
}

impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking",
            Self::Offline => "Unavailable",
            Self::Attention => "Needs attention",
            Self::Downloading => "Downloading",
            Self::Alone => "No peers online",
            Self::Connected => "Connected",
        }
    }
}

pub fn problem(b: &Bucket) -> Option<&'static str> {
    if b.storage_available == Some(false) {
        Some("Storage offline")
    } else if b.conflicts > 0 {
        Some("Conflicts")
    } else if b.held_deletions > 0 {
        Some("Held deletions")
    } else {
        None
    }
}

impl Snapshot {
    pub fn online(&self) -> Option<&Node> {
        self.node.as_ref()?.as_ref().ok()
    }
    pub fn disabled(&self, service: Service) -> bool {
        self.online().is_some_and(|n| match service {
            Service::Fabric => false,
            Service::Vault => !n.vault,
            Service::Astral => n.astral == Some(false),
        })
    }

    pub fn downloads(&self, b: &Bucket) -> bool {
        self.online()
            .is_some_and(|node| node.downloads.contains(&b.id))
    }
    pub fn health(&self) -> Health {
        let node = match &self.node {
            None => return Health::Checking,
            Some(Err(_)) => return Health::Offline,
            Some(Ok(n)) => n,
        };
        let vault_issue = node.vault
            && match &self.buckets {
                Some(Ok(b)) => b.iter().any(|b| problem(b).is_some()),
                Some(Err(_)) => true,
                None => false,
            };
        let astral_issue = !self.disabled(Service::Astral)
            && match &self.astral {
                Some(Ok(a)) => a.outbox_failed > 0,
                Some(Err(_)) => true,
                None => false,
            };
        if vault_issue
            || astral_issue
            || node.pending_admissions > 0
            || node.members.iter().any(|m| m.expires_soon || m.ip_conflict)
        {
            Health::Attention
        } else if !node.downloads.is_empty() {
            Health::Downloading
        } else if node.connected() == 0 {
            Health::Alone
        } else {
            Health::Connected
        }
    }
}

#[derive(Clone)]
pub struct Refresh(watch::Sender<()>);
impl Refresh {
    pub fn now(&self) {
        self.0.send_replace(());
    }
}

pub fn start(
    client: Client,
    events: Sender<Event>,
    menu: watch::Receiver<indicator::Menu>,
) -> Refresh {
    let refresh = Refresh(watch::Sender::new(()));
    let trigger = refresh.clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let tray = indicator::serve(events.clone(), trigger.clone(), menu);
                tokio::join!(
                    tray,
                    poll(
                        &trigger,
                        &events,
                        3,
                        || client.status(),
                        |n, t| Event::Node(Box::new(n), t)
                    ),
                    poll(&trigger, &events, 15, || client.buckets(), Event::Buckets),
                    poll(&trigger, &events, 8, || client.astral(), Event::Astral),
                );
            });
    });
    refresh
}

async fn poll<T, E: std::fmt::Display, F: Future<Output = Result<T, E>>>(
    refresh: &Refresh,
    events: &Sender<Event>,
    seconds: u64,
    query: impl Fn() -> F,
    update: impl Fn(Reply<T>, Duration) -> Event,
) {
    let mut manual = refresh.0.subscribe();
    loop {
        let start = Instant::now();
        let result = query().await.map_err(|e| e.to_string());
        if events.send(update(result, start.elapsed())).await.is_err() {
            return;
        }
        tokio::select! {
            _ = manual.changed() => (),
            _ = tokio::time::sleep(Duration::from_secs(seconds)) => (),
        }
    }
}
