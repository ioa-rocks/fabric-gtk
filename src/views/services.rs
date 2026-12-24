use super::*;
use crate::services::{Reporter, Update, Worker};
use gtk::glib;

pub(super) fn show(p: &Panel, body: &Box) {
    let node = section(
        body,
        "This device",
        Some(link(p, "Diagnostics", Page::Diagnostics)),
    );
    for (service, icon) in [
        (Service::Fabric, "network-wired-symbolic"),
        (Service::Vault, "folder-symbolic"),
        (Service::Astral, "network-server-symbolic"),
    ] {
        let check = &p.diagnostics.checks[service as usize];
        let row = entry(icon, service.name(), &check.summary);
        let tone = match check.state {
            crate::diagnostics::State::Ready => "success",
            crate::diagnostics::State::Unavailable => "warning",
            _ => "neutral",
        };
        badge(&row, check.state.label(), tone);
        append(&node, &row);
    }
    fleet(p, body);
    gallery(p, body);
}

fn fleet(p: &Panel, body: &Box) {
    let watching = p.services.watching;
    let toggle = gtk::Button::with_label(if watching {
        "Stop watching"
    } else {
        "Watch fleet"
    });
    toggle.add_css_class("flat");
    toggle.add_css_class("accent");
    let tx = p.events.clone();
    toggle.connect_clicked(move |_| {
        let _ = tx.try_send(Event::Services(Update::Watch(!watching)));
    });
    let group = section(body, "Fleet", Some(toggle));
    let note = |title: &str, detail: &str| {
        append(&group, &entry("network-workgroup-symbolic", title, detail))
    };
    match &p.services.fleet {
        None if !watching => note(
            "Check other devices",
            "Send status requests to advertised Astral reporters while this page is open.",
        ),
        None => note("Checking reporters…", "Waiting for signed service reports"),
        Some(Err(e)) => note("Fleet unavailable", e),
        Some(Ok(rows)) if rows.is_empty() => note(
            "No reporters found",
            "Only devices advertising fleet status appear here.",
        ),
        Some(Ok(rows)) => {
            for row in rows {
                report(&group, row)
            }
        }
    }
}

fn report(group: &Box, r: &Reporter) {
    let suffix = r
        .device
        .get(r.device.len().saturating_sub(10)..)
        .unwrap_or(&r.device);
    let live = r.status == "live";
    let row = entry(
        "computer-symbolic",
        &format!("{}  ·  …{suffix}", r.node),
        if live {
            "Reporter responded"
        } else {
            "No current service counts"
        },
    );
    row.set_tooltip_text(Some(&r.device));
    badge(&row, &r.status, if live { "success" } else { "warning" });
    append(group, &row);
    if !live {
        return;
    }
    for (name, u) in r.units.iter().flatten() {
        let detail = format!(
            "{} inactive  ·  {} failed  ·  {} missing  ·  {} unknown  ·  {} other",
            u.inactive, u.failed, u.missing, u.unknown, u.other
        );
        let row = entry("", name, &detail);
        row.set_margin_start(52);
        let tone = if u.failed > 0 || u.missing > 0 || u.unknown > 0 {
            "warning"
        } else if u.running > 0 {
            "success"
        } else {
            "neutral"
        };
        badge(&row, &format!("{} running", u.running), tone);
        append(group, &row);
    }
    for (name, runner) in r.runners.iter().flatten() {
        let Some(runner) = runner else {
            let row = entry("", name, "Runner unavailable");
            row.set_margin_start(52);
            append(group, &row);
            continue;
        };
        let pool = &runner.pool;
        let row = entry(
            "",
            name,
            &format!("{} of {} shared slots free", pool.free, pool.limit),
        );
        row.set_margin_start(52);
        append(group, &row);
        for (name, service) in &runner.services {
            let detail = format!(
                "{}  ·  {} running  ·  {} busy  ·  {} ready  ·  {} failed",
                service.runtime, service.running, service.busy, service.ready, service.failed
            );
            let row = entry("", name, &detail);
            row.set_margin_start(80);
            badge(
                &row,
                &service.state,
                match service.state.as_str() {
                    "running" => "success",
                    "dormant" => "neutral",
                    _ => "warning",
                },
            );
            append(group, &row);
        }
    }
}

fn gallery(p: &Panel, body: &Box) {
    let group = section(body, "Gallery on this device", None);
    let workers = match &p.services.local {
        None => {
            return append(
                &group,
                &entry("content-loading-symbolic", "Checking workers…", ""),
            );
        }
        Some(Err(e)) => {
            return append(
                &group,
                &entry(
                    "image-x-generic-symbolic",
                    "Gallery controls unavailable",
                    e,
                ),
            );
        }
        Some(Ok(workers)) => workers,
    };
    let buckets = p
        .data
        .buckets
        .as_ref()
        .and_then(|r| r.as_deref().ok())
        .unwrap_or_default();
    for bucket in buckets {
        let worker = workers.iter().find(|w| w.bucket == bucket.id);
        worker_row(p, &group, &bucket.name, &bucket.id, worker);
    }
    for worker in workers {
        if !buckets.iter().any(|b| b.id == worker.bucket) {
            worker_row(
                p,
                &group,
                "Unavailable bucket",
                &worker.bucket,
                Some(worker),
            );
        }
    }
    if buckets.is_empty() && workers.is_empty() {
        append(
            &group,
            &entry(
                "image-x-generic-symbolic",
                "No local workers",
                "Start indexing from a visible Vault bucket.",
            ),
        );
    }
}

fn worker_row(p: &Panel, group: &Box, name: &str, id: &str, worker: Option<&Worker>) {
    let active = worker.is_some();
    let detail = match worker {
        Some(w) => match w.deferred {
            Some(0) => "Watching for changes".to_owned(),
            Some(n) => format!("{n} deferred  ·  Retrying automatically"),
            None => "Waiting for the first index pass".into(),
        },
        None => "Index local photos and generate previews".into(),
    };
    let short = id.chars().take(8).collect::<String>();
    let row = entry(
        "image-x-generic-symbolic",
        name,
        &format!("{short}  ·  {detail}"),
    );
    row.set_tooltip_text(Some(id));
    let busy = p.services.changing;
    let state = worker.map_or("Stopped", |w| w.state.as_str());
    badge(
        &row,
        state,
        if state == "running" {
            "success"
        } else {
            "neutral"
        },
    );
    let button = gtk::Button::with_label(if active { "Stop" } else { "Start" });
    button.set_valign(Align::Center);
    button.set_sensitive(!busy);
    let tx = p.events.clone();
    let id = id.to_string();
    let name = name.to_string();
    button.connect_clicked(move |button|{
        let tx=tx.clone();
        let id=id.clone();
        if active {
            let _=tx.try_send(Event::Services(Update::Change(id,false)));
            return
        }
        let Some(window)=button.root().and_downcast::<gtk::Window>() else{return};
        let dialog=gtk::AlertDialog::builder()
            .message(format!("Index {name} on this device?"))
            .detail(format!("Gallery will keep precise GPS and previews unencrypted in your local profile. It only reads photos already held here and publishes nothing. The worker keeps running after you close this window. Stopping retains the index.\n\nBucket {id}"))
            .buttons(["Cancel","Start indexing"])
            .default_button(0).cancel_button(0).build();
        glib::spawn_future_local(async move{
            if matches!(dialog.choose_future(Some(&window)).await,Ok(1)){
                let _=tx.try_send(Event::Services(Update::Change(id,true)));
            }
        });
    });
    row.append(&button);
    append(group, &row);
}
