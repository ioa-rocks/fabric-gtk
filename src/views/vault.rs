use super::*;
use crate::monitor::problem;
use fabric_client::Bucket;
use gtk::gio;

fn bucket_row(p: &Panel, b: &Bucket) -> Box {
    let detail = format!(
        "{} of {} files local   ·   {}",
        b.held,
        b.files,
        match b.placement.as_str() {
            "full" => "Full copy",
            "cache" => "On demand",
            "" => "Unsubscribed",
            mode => mode,
        }
    );
    let row = entry("folder-symbolic", &b.name, &detail);
    if let Some(issue) = problem(b) {
        badge(&row, issue, "warning");
    } else if p.data.downloads(b) {
        badge(&row, "Downloading", "accent");
    } else if b.files == 0 {
        badge(&row, "Empty", "neutral");
    } else if b.held == b.files {
        badge(&row, "All local", "success");
    } else {
        badge(&row, "Partial", "neutral");
    }
    row
}

pub(super) fn list(p: &Panel, body: &Box, compact: bool) {
    let group = section(
        body,
        "Buckets",
        compact.then(|| link(p, "All buckets", Page::Vault)),
    );
    let Some(items) = service(p, &group, Service::Vault, &p.data.buckets) else {
        return;
    };
    if items.is_empty() {
        append(
            &group,
            &entry(
                "folder-symbolic",
                "No buckets",
                "Buckets will appear here when you create or join one",
            ),
        );
    }
    for b in items.iter().take(if compact { 3 } else { usize::MAX }) {
        let row = bucket_row(p, b);
        row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        let btn = gtk::Button::builder()
            .child(&row)
            .css_classes(["flat", "bucket"])
            .build();
        let tx = p.events.clone();
        let id = b.id.clone();
        btn.connect_clicked(move |_| {
            let _ = tx.try_send(Event::Open(Page::Bucket(id.clone()), None));
        });
        append(&group, &btn);
    }
}

pub(super) fn detail(p: &Panel, body: &Box, id: &str) {
    let Some(items) = service(p, body, Service::Vault, &p.data.buckets) else {
        return;
    };
    let Some(b) = items.iter().find(|x| x.id == id) else {
        unavailable(p, body, "Bucket", "No longer listed by this Vault");
        return;
    };
    let group = section(
        body,
        "Local copy",
        Some(link(p, "Access", Page::Access(format!("bucket:{}", b.id)))),
    );
    append(&group, &bucket_row(p, b));
    if let Some(access) = &b.participation {
        fact(
            &group,
            "Local participation",
            match access.as_str() {
                "share" => "Share",
                "pull" => "Pull only",
                "metadata" => "Metadata only",
                "deny" => "Denied",
                other => other,
            },
        );
    }
    if let Some(available) = b.storage_available {
        fact(
            &group,
            "Storage",
            if available { "Available" } else { "Offline" },
        );
    }
    if b.placement == "cache" {
        if let Some(bytes) = b.cache_bytes {
            fact(&group, "Cached", gtk::glib::format_size(bytes));
        }
        if let Some(limit) = b.keep.filter(|&n| n > 0) {
            fact(&group, "Cache budget", gtk::glib::format_size(limit));
        }
        if let Some(count) = b.cache_unconfirmed {
            fact(&group, "Awaiting another copy", count);
        }
    }
    fact(&group, "Objects", b.objects);
    fact(&group, "Conflicts", b.conflicts);
    fact(&group, "Held deletions", b.held_deletions);
    fact(&group, "Bucket ID", &b.id);
    fact(&group, "Owner", &b.owner);
    replicas(body, b);
    let locations = section(body, "Folders", None);
    if b.folder.is_empty() && b.mounts.is_empty() {
        append(
            &locations,
            &entry(
                "folder-symbolic",
                "No local folder",
                "This bucket has no folder binding or mount",
            ),
        );
    }
    for path in std::iter::once(&b.folder)
        .chain(&b.mounts)
        .filter(|s| !s.is_empty())
    {
        let row = entry("folder-open-symbolic", path, "");
        let open = gtk::Button::with_label("Open Folder");
        let file = gio::File::for_path(path);
        let overlay = p.overlay.downgrade();
        open.connect_clicked(move |_| {
            let overlay = overlay.clone();
            gio::AppInfo::launch_default_for_uri_async(
                &file.uri(),
                None::<&gio::AppLaunchContext>,
                None::<&gio::Cancellable>,
                move |result| {
                    if let Err(err) = result
                        && let Some(overlay) = overlay.upgrade()
                    {
                        overlay.add_toast(adw::Toast::new(&err.to_string()));
                    }
                },
            );
        });
        row.append(&open);
        append(&locations, &row);
    }
}

fn replicas(body: &Box, b: &Bucket) {
    let group = section(body, "Last peer reports", None);
    if b.peers.is_empty() {
        append(
            &group,
            &entry(
                "computer-symbolic",
                "No reports yet",
                "Only peers reporting this bucket appear here",
            ),
        );
    }
    for peer in &b.peers {
        let at = gtk::glib::DateTime::from_unix_local(peer.at / 1_000_000_000)
            .and_then(|d| d.format("%b %e, %H:%M:%S"))
            .map(|s| s.to_string())
            .unwrap_or_default();
        let mode = match peer.mode.as_str() {
            "full" if peer.folder => "Working folder",
            "full" => "Full copy",
            "cache" => "On demand",
            "" => "Unsubscribed",
            other => other,
        };
        let row = entry(
            "computer-symbolic",
            &peer.name,
            &format!(
                "{} / {} held   ·   {mode}   ·   {at}",
                peer.held, peer.files
            ),
        );
        row.set_tooltip_text(Some(&peer.peer_id));
        if peer.connected {
            badge(&row, "Online", "success");
        } else {
            badge(&row, "Offline", "neutral");
        }
        append(&group, &row);
    }
}
