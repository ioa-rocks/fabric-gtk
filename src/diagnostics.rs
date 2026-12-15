//! A short, local history of sampled changes. Never persist it or fetch payloads.
mod observations;
#[cfg(test)]
mod tests;

use crate::monitor::Snapshot;
use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Fabric,
    Vault,
    Astral,
}

impl Service {
    pub const ALL: [Self; 3] = [Self::Fabric, Self::Vault, Self::Astral];
    pub fn name(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Vault => "Vault",
            Self::Astral => "Astral",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Checking,
    Ready,
    Disabled,
    Unavailable,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking",
            Self::Ready => "Ready",
            Self::Disabled => "Disabled",
            Self::Unavailable => "Unavailable",
        }
    }
}

#[derive(Default)]
pub struct Check {
    pub state: State,
    pub timing: String,
    // Only fixed phrases and aggregate counts are allowed on the clipboard.
    pub summary: String,
    pub detail: String,
    values: BTreeMap<String, (String, String)>,
}

pub struct Change {
    pub time: String,
    pub service: Service,
    pub title: String,
    pub detail: String,
    pub warning: bool,
}

const LIMIT: usize = 100;

#[derive(Default)]
pub struct Diagnostics {
    pub checks: [Check; 3],
    pub recent: VecDeque<Change>,
    pub revision: u64,
}

impl Diagnostics {
    pub fn record(&mut self, data: &Snapshot, service: Service, elapsed: Duration) {
        let now = gtk::glib::DateTime::now_local().unwrap();
        let time = now.format("%H:%M:%S").unwrap().to_string();
        let millis = elapsed.as_millis();
        let duration = if millis == 0 {
            "<1 ms".to_owned()
        } else {
            format!("{millis} ms")
        };
        self.checks[service as usize].timing = format!("{time}   ·   {duration}");
        if service != Service::Fabric && data.node.is_none() {
            // Wait for the first Fabric check to distinguish missing sockets from opt-outs.
            return;
        }
        self.observe(data, service, &time);
        // Fabric knows which optional sockets are deliberately absent.
        if service == Service::Fabric {
            for other in [Service::Vault, Service::Astral] {
                if data.disabled(other)
                    || matches!(
                        self.checks[other as usize].state,
                        State::Checking | State::Disabled
                    )
                {
                    self.observe(data, other, &time);
                }
            }
        }
    }

    fn observe(&mut self, data: &Snapshot, service: Service, time: &str) {
        let next = observations::collect(data, service);
        let prev = &mut self.checks[service as usize];
        let mut push = |title: String, detail: String| {
            self.revision += 1;
            if self.recent.len() == LIMIT {
                self.recent.pop_back();
            }
            self.recent.push_front(Change {
                time: time.into(),
                service,
                title,
                detail,
                warning: next.state == State::Unavailable,
            });
        };
        if prev.state != next.state || prev.detail != next.detail {
            let title = if prev.state == State::Unavailable && next.state == State::Ready {
                "Recovered"
            } else {
                next.state.label()
            };
            let detail = if next.detail.is_empty() {
                &next.summary
            } else {
                &next.detail
            };
            push(title.into(), detail.replace('\n', " · "));
        } else if next.state == State::Ready {
            for (key, (label, value)) in &next.values {
                match prev.values.get(key) {
                    None => push(label.clone(), format!("New   ·   {value}")),
                    Some((_, old)) if old != value => {
                        push(label.clone(), format!("{old}   →   {value}"))
                    }
                    _ => {}
                }
            }
            for (key, (label, _)) in &prev.values {
                if !next.values.contains_key(key) {
                    push(label.clone(), "No longer listed".into());
                }
            }
        }
        *prev = Check {
            timing: std::mem::take(&mut prev.timing),
            ..next
        };
    }

    pub fn summary(&self) -> String {
        let mut lines = vec!["Fabric Desktop • Local service checks".to_owned()];
        for (service, check) in Service::ALL.into_iter().zip(&self.checks) {
            lines.push(format!(
                "{}  {}  {}  {}",
                service.name(),
                check.state.label(),
                check.timing,
                check.summary.replace('\n', " · ")
            ));
        }
        lines.join("\n")
    }
}
