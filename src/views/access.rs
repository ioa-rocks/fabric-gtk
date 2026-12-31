//! Local grant inventory, independent from the profile and its contact book.
//! Only the Fabric CLI interprets signed chains and writes the circle ledger.
use super::*;
use gtk::{gio, glib};
use serde::Deserialize;
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf};

const KINDS: [&str; 6] = [
    "Unclassified",
    "Person",
    "Agent",
    "Service",
    "Device",
    "Organization",
];

pub(super) fn kinds(selected: Option<&str>) -> adw::ComboRow {
    let index = KINDS
        .iter()
        .position(|s| selected.is_some_and(|k| k.eq_ignore_ascii_case(s)))
        .unwrap_or(0);
    adw::ComboRow::builder()
        .title("Local category")
        .model(&gtk::StringList::new(&KINDS))
        .selected(index as u32)
        .build()
}

pub(super) fn kind(row: &adw::ComboRow) -> Option<String> {
    let i = row.selected() as usize;
    KINDS
        .get(i)
        .filter(|_| i != 0)
        .map(|s| s.to_ascii_lowercase())
}

pub(super) fn icon(kind: Option<&str>) -> &'static str {
    match kind {
        Some("agent") => "applications-science-symbolic",
        Some("service") => "system-run-symbolic",
        Some("device") => "computer-symbolic",
        Some("organization") => "system-users-symbolic",
        _ => "avatar-default-symbolic",
    }
}

pub(super) fn binary() -> PathBuf {
    if let Some(bin) = std::env::var_os("FABRIC_BIN")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return bin;
    }
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("fabric-rs"))
        .filter(|bin| bin.is_file())
        .unwrap_or_else(|| "fabric-rs".into())
}

#[derive(Deserialize)]
struct Inventory {
    circle: String,
    grants: Vec<Grant>,
}
#[derive(Deserialize, Clone)]
struct Grant {
    id: String,
    audience: String,
    label: String,
    kind: Option<String>,
    verbs: Vec<String>,
    resources: Vec<Scope>,
    status: String,
    delegation: u64,
    expires: i64,
    device_issued: bool,
}
#[derive(Deserialize, Clone)]
struct Scope {
    kind: String,
    name: String,
}

impl Scope {
    fn display(&self) -> String {
        match self.kind.as_str() {
            "subject" => self.name.clone(),
            _ => format!("{}:{}", self.kind, self.name),
        }
    }
    fn covers(&self, target: &str) -> bool {
        if self.kind == "board" {
            return self
                .name
                .split_once('/')
                .is_some_and(|(_, name)| name == target);
        }
        let pattern = self.display();
        if pattern == "*" {
            return target.starts_with("subject:");
        }
        match pattern.strip_suffix('*') {
            Some(prefix) => target.starts_with(prefix),
            None => pattern == target,
        }
    }
}

impl Grant {
    fn summary(&self) -> String {
        let scopes = self
            .resources
            .iter()
            .map(Scope::display)
            .collect::<Vec<_>>()
            .join(", ");
        let role = if self.delegation > 0 {
            "Manage publishers".to_owned()
        } else {
            self.verbs.join(", ")
        };
        format!("{role}  ·  {scopes}")
    }
    fn name(&self) -> &str {
        if self.label.is_empty() {
            "Unlabelled key"
        } else {
            &self.label
        }
    }
}

#[derive(Clone)]
struct View {
    target: glib::WeakRef<Box>,
    state: PathBuf,
    scope: Option<String>,
}

pub(super) fn show(p: &Panel, body: &Box, scope: Option<String>) {
    let group = Box::new(Vertical, 0);
    body.append(&group);
    load(&group, p.client.workspace().to_owned(), scope);
}

pub(super) fn load(group: &Box, state: PathBuf, scope: Option<String>) {
    let view = View {
        target: group.downgrade(),
        state,
        scope,
    };
    view.refresh(None);
}

struct Edit {
    args: Vec<String>,
    secret: String,
    notice: String,
}

async fn call(state: &std::path::Path, args: &[String], secret: String) -> Result<String, String> {
    let mut argv: Vec<OsString> = vec![
        binary().into_os_string(),
        "circle".into(),
        "--state".into(),
        state.into(),
        "grant".into(),
    ];
    argv.extend(args.iter().map(OsString::from));
    let proc = gio::Subprocess::newv(
        &argv.iter().map(|s| s.as_os_str()).collect::<Vec<_>>(),
        gio::SubprocessFlags::STDIN_PIPE
            | gio::SubprocessFlags::STDOUT_PIPE
            | gio::SubprocessFlags::STDERR_PIPE,
    )
    .map_err(|_| "Install Fabric with identity support or set FABRIC_BIN to the current binary.")?;
    let (out, err) = proc
        .communicate_utf8_future(Some(secret))
        .await
        .map_err(|e| e.to_string())?;
    if !proc.is_successful() {
        return Err(err.unwrap_or_default().trim().chars().take(360).collect());
    }
    Ok(out.unwrap_or_default().to_string())
}

fn message(body: &Box, text: &str, style: &str) {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .margin_top(10)
        .build();
    label.add_css_class(style);
    body.append(&label);
}

impl View {
    fn refresh(&self, edit: Option<Edit>) {
        let Some(body) = self.target.upgrade() else {
            return;
        };
        body.set_sensitive(false);
        let busy = gtk::Spinner::builder()
            .spinning(true)
            .margin_top(12)
            .build();
        body.prepend(&busy);
        let view = self.clone();
        glib::spawn_future_local(async move {
            let result = if let Some(edit) = edit {
                Some(
                    call(&view.state, &edit.args, edit.secret)
                        .await
                        .map(|_| edit.notice),
                )
            } else {
                None
            };
            let data = call(
                &view.state,
                &["list".into(), "--json".into()],
                String::new(),
            )
            .await
            .and_then(|raw| serde_json::from_str::<Inventory>(&raw).map_err(|e| e.to_string()));
            body.set_sensitive(true);
            while let Some(child) = body.first_child() {
                body.remove(&child);
            }
            if let Some(result) = result {
                match result {
                    Ok(note) => message(&body, &note, "success"),
                    Err(e) => message(&body, &e, "error"),
                }
            }
            match data {
                Ok(inventory) => view.render(&body, inventory),
                Err(e) => {
                    let group = section(&body, "Local grants", None);
                    append(
                        &group,
                        &entry("dialog-warning-symbolic", "Grant inventory unavailable", &e),
                    );
                }
            }
        });
    }

    fn render(&self, body: &Box, inventory: Inventory) {
        let btn = gtk::Button::with_label("Issue grant");
        let view = self.clone();
        let circle = inventory.circle.clone();
        btn.connect_clicked(move |_| view.issue(&circle, None));
        let group = section(body, "Local grants", Some(btn));
        let scope = self.scope.as_deref();
        let label = scope.unwrap_or("Grants issued here, grouped by recipient key");
        append(
            &group,
            &entry("dialog-password-symbolic", label, &inventory.circle),
        );
        let mut by_key: BTreeMap<&str, Vec<&Grant>> = BTreeMap::new();
        for grant in &inventory.grants {
            if scope.is_none_or(|s| grant.resources.iter().any(|r| r.covers(s))) {
                by_key.entry(&grant.audience).or_default().push(grant);
            }
        }
        if by_key.is_empty() {
            append(
                &group,
                &entry(
                    "dialog-information-symbolic",
                    "No matching local grants",
                    "Circle membership and grants from other issuers are separate.",
                ),
            );
        }
        for (key, grants) in by_key {
            let last = grants.last().unwrap();
            let row = entry(icon(last.kind.as_deref()), last.name(), key);
            badge(
                &row,
                last.kind.as_deref().unwrap_or("unclassified"),
                "neutral",
            );
            let copy = gtk::Button::with_label("Copy DID");
            let did = key.to_owned();
            copy.connect_clicked(move |b| b.clipboard().set_text(&did));
            row.append(&copy);
            let add = gtk::Button::with_label("Grant");
            let view = self.clone();
            let circle = inventory.circle.clone();
            let recipient = (*last).clone();
            add.connect_clicked(move |_| view.issue(&circle, Some(&recipient)));
            row.append(&add);
            append(&group, &row);
            for grant in grants {
                let expires = glib::DateTime::from_unix_local(grant.expires)
                    .ok()
                    .and_then(|d| d.format("%Y-%m-%d %H:%M").ok())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| grant.expires.to_string());
                let detail = format!("{} · expires {expires} · {}", grant.name(), grant.id);
                let row = entry("", &grant.summary(), &detail);
                row.set_margin_start(24);
                let issued = grant.status == "issued";
                badge(
                    &row,
                    &grant.status,
                    if issued { "success" } else { "neutral" },
                );
                if issued {
                    let button = gtk::Button::with_label("Revoke");
                    let view = self.clone();
                    let circle = inventory.circle.clone();
                    let item = grant.clone();
                    button.connect_clicked(move |_| view.revoke(&circle, &item));
                    row.append(&button);
                }
                append(&group, &row);
            }
        }
        message(
            body,
            "Categories and labels are local. A key can hold several grants. Revoking a grant removes all of its listed permissions after propagation.",
            "dim-label",
        );
    }

    fn revoke(&self, circle: &str, g: &Grant) {
        let Some(body) = self.target.upgrade() else {
            return;
        };
        let description = format!(
            "{}\n{}\n{}\nGrant {}\nCircle {}\nDelegated access under this grant will also stop.",
            g.name(),
            g.audience,
            g.summary(),
            g.id,
            circle
        );
        let dialog = adw::AlertDialog::builder()
            .heading("Revoke this entire grant?")
            .body(description)
            .build();
        let secret = password(&dialog, g.device_issued);
        buttons(&dialog, "Revoke", true);
        let view = self.clone();
        let args = vec![
            "revoke".into(),
            g.id.clone(),
            "--expect-circle".into(),
            circle.into(),
            "--passphrase-file".into(),
            "/dev/stdin".into(),
        ];
        dialog.connect_response(Some("apply"), move |_, _| {
            view.refresh(Some(Edit {
                args: args.clone(),
                secret: take(&secret),
                notice: "Grant revoked locally. Remote enforcement follows propagation.".into(),
            }));
        });
        dialog.present(Some(&body));
    }

    fn issue(&self, circle: &str, recipient: Option<&Grant>) {
        let Some(body) = self.target.upgrade() else {
            return;
        };
        let description = format!(
            "Confirm the recipient key independently. Share the saved proof with its holder. A blob grant covers the entire bucket by digest.\nCircle {circle}"
        );
        let dialog = adw::AlertDialog::builder()
            .heading("Issue a one-day grant")
            .body(description)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let field = |title: &str, initial: Option<&str>| {
            let row = adw::EntryRow::builder()
                .title(title)
                .text(initial.unwrap_or_default())
                .editable(initial.is_none())
                .build();
            list.append(&row);
            row
        };
        let did = field("Recipient did:key", recipient.map(|g| g.audience.as_str()));
        let label = field("Local label", None);
        if let Some(g) = recipient {
            label.set_text(&g.label);
        }
        let category = kinds(recipient.and_then(|g| g.kind.as_deref()));
        list.append(&category);
        let resource = field("Exact subject:name or bucket:ID", self.scope.as_deref());
        let verbs = ["read", "publish", "claim", "ack", "blob"];
        let verb = adw::ComboRow::builder()
            .title("Permission")
            .model(&gtk::StringList::new(&verbs))
            .selected(
                if self
                    .scope
                    .as_deref()
                    .is_some_and(|s| s.starts_with("bucket:"))
                {
                    4
                } else {
                    0
                },
            )
            .build();
        list.append(&verb);
        let path = field("New proof file (absolute path)", None);
        let secret = adw::PasswordEntryRow::builder()
            .title("Circle passphrase")
            .build();
        list.append(&secret);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(390)
            .child(&list)
            .build();
        dialog.set_extra_child(Some(&scroll));
        buttons(&dialog, "Issue", false);
        let view = self.clone();
        let circle = circle.to_string();
        dialog.connect_response(Some("apply"), move |_, _| {
            let res = resource.text().to_string();
            let out = path.text().to_string();
            let op = verbs[verb.selected() as usize];
            if !valid_scope(&res, op) || !std::path::Path::new(&out).is_absolute()
                || !did.text().starts_with("did:key:") {
                if let Some(body) = view.target.upgrade() {
                    let hint = "Use a did:key, an absolute output path and an exact resource. Use blob for bucket reads and a subject verb for Astral.";
                    message(&body, hint, "error");
                }
                return;
            }
            let mut args = vec![
                "issue".into(), "--expect-circle".into(), circle.clone(),
                "--to".into(), did.text().trim().into(), "--res".into(), res,
                "--verbs".into(), op.into(), "--days".into(), "1".into(),
                "--out".into(), out.clone(), "--passphrase-file".into(), "/dev/stdin".into(),
                format!("--label={}", label.text().trim()),
            ];
            if let Some(k) = kind(&category) {
                args.push(format!("--identity-kind={k}"));
            }
            view.refresh(Some(Edit {
                args,
                secret: take(&secret),
                notice: format!("Public proof saved to {out}"),
            }));
        });
        dialog.present(Some(&body));
    }
}

fn valid_scope(res: &str, op: &str) -> bool {
    if let Some(id) = res.strip_prefix("bucket:") {
        id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()) && op == "blob"
    } else {
        res.starts_with("subject:")
            && res.len() > 8
            && !res.contains('*')
            && matches!(op, "read" | "publish" | "claim" | "ack")
    }
}

fn password(dialog: &adw::AlertDialog, device: bool) -> adw::PasswordEntryRow {
    let row = adw::PasswordEntryRow::builder()
        .title("Circle passphrase")
        .build();
    if !device {
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        list.append(&row);
        dialog.set_extra_child(Some(&list));
    }
    row
}
fn take(row: &adw::PasswordEntryRow) -> String {
    let value = row.text().to_string();
    row.set_text("");
    value
}
fn buttons(dialog: &adw::AlertDialog, title: &str, destructive: bool) {
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("apply", title);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.set_response_appearance(
        "apply",
        if destructive {
            adw::ResponseAppearance::Destructive
        } else {
            adw::ResponseAppearance::Suggested
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_include_existing_patterns_and_journal_scopes() {
        let covers = |kind: &str, name: &str, target: &str| {
            Scope {
                kind: kind.into(),
                name: name.into(),
            }
            .covers(target)
        };
        assert!(covers("subject", "subject:work/*", "subject:work/tasks"));
        assert!(!covers("subject", "subject:work", "subject:work/tasks"));
        assert!(!covers("subject", "*", "bucket:abcd"));
        assert!(covers(
            "board",
            "journal/subject:private/1",
            "subject:private/1"
        ));
        assert!(!covers(
            "board",
            "journal/subject:private/1",
            "subject:private/2"
        ));
        assert!(covers("bucket", "abcd*", "bucket:abcdef"));
        assert!(!covers("bucket", "abcd", "bucket:abcdef"));
    }

    #[test]
    fn issue_only_one_exact_resource() {
        assert!(valid_scope("subject:alpha", "claim"));
        assert!(!valid_scope("subject:*", "publish"));
        assert!(!valid_scope("subject:alpha", "blob"));
        let bucket = format!("bucket:{}", "a".repeat(64));
        assert!(valid_scope(&bucket, "blob"));
        assert!(!valid_scope(&bucket, "publish"));
        assert!(!valid_scope("bucket:*", "blob"));
    }
}
