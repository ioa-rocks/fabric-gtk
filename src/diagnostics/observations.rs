//! Compare stable fields only. Ping jitter and report timestamps are not changes.
use super::{Check, Service, State};
use crate::monitor::{Reply, Snapshot};
use fabric_client::{Astral, Bucket, Node};

pub(super) fn collect(data: &Snapshot, service: Service) -> Check {
    if data.disabled(service) {
        return Check {
            state: State::Disabled,
            ..Default::default()
        };
    }
    match service {
        Service::Fabric => inspect(&data.node, fabric),
        Service::Vault => inspect(&data.buckets, |b, c| vault(b, c)),
        Service::Astral => inspect(&data.astral, astral),
    }
}

fn inspect<T>(reply: &Option<Reply<T>>, summarize: impl FnOnce(&T, &mut Check) -> String) -> Check {
    let mut c = Check::default();
    match reply {
        Some(Ok(value)) => {
            c.state = State::Ready;
            c.summary = summarize(value, &mut c);
        }
        Some(Err(e)) => {
            c.state = State::Unavailable;
            c.detail = e.chars().take(512).collect();
        }
        None => {}
    }
    c
}

impl Check {
    fn track(&mut self, key: impl Into<String>, label: &str, value: impl Into<String>) {
        self.values
            .insert(key.into(), (label.to_owned(), value.into()));
    }
}

fn fabric(n: &Node, c: &mut Check) -> String {
    for m in &n.members {
        let path = m
            .links
            .first()
            .map(|l| format!("{} {}", l.path, l.transport))
            .unwrap_or_else(|| "offline".into());
        c.track(&m.peer, &m.name, path);
    }
    c.track("network", "Reachability", &n.nat);
    c.track(
        "overlay",
        "Overlay",
        format!(
            "TUN {}   ·   DNS {}",
            n.interface
                .as_deref()
                .unwrap_or(if n.overlay { "on" } else { "off" }),
            n.dns_suffix
                .as_deref()
                .unwrap_or(if n.dns { "on" } else { "off" })
        ),
    );
    c.track(
        "admissions",
        "Join requests",
        n.pending_admissions.to_string(),
    );
    c.track(
        "fetches",
        "Downloading buckets",
        n.downloads.len().to_string(),
    );
    format!(
        "{} / {} peers online\n{} downloading",
        n.connected(),
        n.members.len(),
        n.downloads.len()
    )
}

fn vault(buckets: &[Bucket], c: &mut Check) -> String {
    let mut files = 0u128;
    let mut held = 0u128;
    for b in buckets {
        files += b.files as u128;
        held += b.held as u128;
        let mut local = format!("{} / {} local", b.held, b.files);
        if b.conflicts > 0 {
            local.push_str(&format!(" · {}", count(b.conflicts, "conflict")));
        }
        if b.held_deletions > 0 {
            local.push_str(&format!(" · {}", count(b.held_deletions, "held deletion")));
        }
        if b.storage_available == Some(false) {
            local.push_str(" · storage offline");
        }
        c.track(&b.id, &b.name, local);
        c.track(
            format!("{}/mode", b.id),
            &format!("{} policy", b.name),
            format!(
                "{} · {}",
                b.participation.as_deref().unwrap_or("unknown"),
                if b.placement.is_empty() {
                    "unsubscribed"
                } else {
                    &b.placement
                }
            ),
        );
        for p in &b.peers {
            c.track(
                format!("{}/{}", b.id, p.peer_id),
                &format!("{} · {}", b.name, p.name),
                format!(
                    "{} / {} held · {}",
                    p.held,
                    p.files,
                    if p.connected { "online" } else { "offline" }
                ),
            );
        }
    }
    format!(
        "{}\n{held} / {files} local",
        count(buckets.len() as u64, "bucket")
    )
}

fn count(n: u64, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn astral(a: &Astral, c: &mut Check) -> String {
    c.track(
        "outbox",
        "Outbox",
        format!("{} queued · {} failed", a.outbox, a.outbox_failed),
    );
    for s in &a.hosted {
        let mut status = if s.delivery == "board" {
            s.last_seq
                .map(|n| count(n, "post"))
                .unwrap_or_else(|| "Board".into())
        } else {
            format!("{} pending · {}", s.pending, count(s.calls, "call"))
        };
        if s.draining {
            status.push_str(" · draining");
        }
        c.track(format!("subject/{}", s.name), &s.name, status);
    }
    for p in &a.placements {
        let mode = if p.selected {
            "Pinned"
        } else if p.spread {
            "Spread"
        } else {
            "Automatic"
        };
        c.track(
            format!("route/{}/{}", p.name, p.host),
            &p.name,
            format!(
                "{mode} route{}",
                if p.draining { " · draining" } else { "" }
            ),
        );
    }
    let boards = a.hosted.iter().filter(|s| s.delivery == "board");
    let posts = boards
        .clone()
        .try_fold(0u64, |sum, s| sum.checked_add(s.last_seq?));
    let mut line = count(boards.count() as u64, "board");
    if let Some(n) = posts {
        line.push_str(&format!(" · {}", count(n, "post")));
    }
    format!("{line}\n{} queued · {} failed", a.outbox, a.outbox_failed)
}
