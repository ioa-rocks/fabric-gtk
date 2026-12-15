use super::*;
use fabric_client::Node;

pub(super) fn show(p: &Panel, body: &Box) {
    let Some(node) = service(p, body, Service::Fabric, &p.data.node) else {
        body.append(&link(p, "View connection settings", Page::Preferences));
        return;
    };
    match &p.page {
        Page::Overview => {
            banner(body, node);
            if node.pending_admissions > 0 {
                body.append(&link(
                    p,
                    &format!("{} pending join requests", node.pending_admissions),
                    Page::Circles,
                ));
            }
            vault::list(p, body, true);
            devices(p, body, node, true);
            if p.data.disabled(Service::Astral) {
                return;
            }
            if let Some(Err(e)) = &p.data.astral {
                unavailable(p, body, "Astral", e);
            }
            if let Some(Ok(a)) = &p.data.astral
                && a.outbox_failed > 0
            {
                body.append(&link(
                    p,
                    &format!("{} failed Astral messages", a.outbox_failed),
                    Page::Astral,
                ));
            }
        }
        Page::Devices => {
            let group = section(body, "This device", None);
            append(&group, &entry("computer-symbolic", &node.name, &node.agent));
            fact(&group, "Peer ID", &node.local);
            fact(&group, "Overlay address", &node.ip);
            fact(
                &group,
                "TUN",
                node.interface.as_deref().unwrap_or(on_off(node.overlay)),
            );
            fact(
                &group,
                "DNS",
                node.dns_suffix.as_deref().unwrap_or(on_off(node.dns)),
            );
            fact(&group, "Reachability", &node.nat);
            devices(p, body, node, false);
        }
        Page::Circles => {
            let group = section(body, "Active circle", None);
            fact(&group, "Name", &node.circle_name);
            fact(&group, "Circle ID", &node.circle);
            fact(&group, "Other devices", node.members.len());
            let gate = section(body, "Gate services", None);
            fact(&gate, "Listed", on_off(node.listed));
            fact(&gate, "Relay", on_off(node.relay));
            fact(&gate, "Admission queue", on_off(node.queue_host));
            if node.queue_host {
                fact(&gate, "Pending requests", node.pending_admissions);
            }
        }
        _ => unreachable!(),
    }
}

fn on_off(active: bool) -> &'static str {
    if active { "On" } else { "Off" }
}

fn banner(body: &Box, node: &Node) {
    let hero = gtk::Overlay::new();
    hero.set_overflow(gtk::Overflow::Hidden);
    hero.add_css_class("hero");
    let text = Box::new(Vertical, 6);
    text.add_css_class("hero-text");
    let connected = node.connected();
    let status = if connected == 0 {
        "●   Running locally"
    } else {
        "●   Connected"
    };
    text.append(&label(status, "signal"));
    text.append(&label(
        if node.name.is_empty() {
            &node.local
        } else {
            &node.name
        },
        "title-1",
    ));
    let mut line = format!("{} of {} peers online", connected, node.members.len());
    if !node.ip.is_empty() {
        line.push_str(&format!("    ·    {}", node.ip));
    }
    text.append(&label(&line, "detail"));
    hero.set_child(Some(&text));
    hero.add_overlay(&artwork::constellation());
    body.append(&hero);
}

fn devices(p: &Panel, body: &Box, node: &Node, compact: bool) {
    let group = section(
        body,
        "Other devices",
        compact.then(|| link(p, "All devices", Page::Devices)),
    );
    if node.members.is_empty() {
        append(
            &group,
            &entry(
                "computer-symbolic",
                "No other devices",
                "Only this device is in the circle",
            ),
        );
    }
    for m in node
        .members
        .iter()
        .take(if compact { 3 } else { usize::MAX })
    {
        let mut details = Vec::new();
        if let Some(ip) = &m.ip {
            details.push(ip.clone());
        }
        let (state, color) = if let Some(l) = m.links.first() {
            if !l.transport.is_empty() {
                details.push(l.transport.to_uppercase());
            }
            if let Some(ms) = l.rtt_ms {
                details.push(format!("{ms:.0} ms"));
            }
            (
                if l.path == "direct" {
                    "Direct"
                } else {
                    "Relayed"
                },
                "success",
            )
        } else {
            ("Offline", "neutral")
        };
        let name = if m.name.is_empty() { &m.peer } else { &m.name };
        let row = entry("computer-symbolic", name, &details.join("   ·   "));
        if m.ip_conflict {
            badge(&row, "IP conflict", "warning");
        }
        if m.expires_soon {
            badge(&row, "Expiring", "warning");
        }
        badge(&row, state, color);
        append(&group, &row);
    }
}
