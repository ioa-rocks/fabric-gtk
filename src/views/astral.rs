use super::*;

pub(super) fn show(p: &Panel, body: &Box) {
    let Some(a) = service(p, body, Service::Astral, &p.data.astral) else {
        return;
    };
    let group = section(
        body,
        "Outbox",
        Some(link(p, "Diagnostics", Page::Diagnostics)),
    );
    let row = entry(
        "mail-send-symbolic",
        &format!("{} queued", a.outbox),
        "Waiting on this device for delivery",
    );
    badge(
        &row,
        &format!("{} failed", a.outbox_failed),
        if a.outbox_failed > 0 {
            "warning"
        } else {
            "neutral"
        },
    );
    append(&group, &row);
    let subjects = section(body, "Hosted here", None);
    if a.hosted.is_empty() {
        append(
            &subjects,
            &entry("network-server-symbolic", "No hosted subjects", ""),
        );
    }
    for s in &a.hosted {
        let board = s.delivery == "board";
        let row = if board {
            entry(
                "view-list-symbolic",
                &s.name,
                "Board   ·   Independent readers",
            )
        } else {
            let delivery = match s.delivery.as_str() {
                "shared" if s.spread => "Shared queue   ·   Spread",
                "shared" => "Shared queue",
                "exclusive" => "Exclusive queue",
                other => other,
            };
            entry(
                "network-server-symbolic",
                &s.name,
                &format!("{delivery}   ·   {} calls", s.calls),
            )
        };
        if s.draining {
            badge(&row, "Draining", "warning");
        }
        if board {
            if let Some(seq) = s.last_seq {
                let count = if seq == 1 {
                    "1 post".into()
                } else {
                    format!("{seq} posts")
                };
                badge(&row, &count, "accent");
            }
        } else {
            badge(&row, &format!("{} pending", s.pending), "neutral");
        }
        row.append(&link(p, "Access", Page::Access(s.name.clone())));
        append(&subjects, &row);
    }
    let routes = section(body, "Remote hosts", None);
    if a.placements.is_empty() {
        append(
            &routes,
            &entry("network-server-symbolic", "No remote hosts listed", ""),
        );
    }
    for r in &a.placements {
        let device = p
            .data
            .online()
            .and_then(|n| n.members.iter().find(|m| m.peer == r.host));
        let mode = if r.selected {
            "Pinned"
        } else if r.spread {
            "Spread"
        } else {
            "Automatic"
        };
        let host = device.map_or(r.host.as_str(), |m| &m.name);
        let row = entry(
            "computer-symbolic",
            &r.name,
            &format!("{host}   ·   {mode}"),
        );
        row.set_tooltip_text(Some(&r.host));
        if r.draining {
            badge(&row, "Draining", "warning");
        }
        match device {
            Some(m) if !m.links.is_empty() => badge(&row, "Online", "success"),
            Some(_) => badge(&row, "Offline", "neutral"),
            None => badge(&row, "Unknown", "neutral"),
        }
        append(&routes, &row);
    }
}
