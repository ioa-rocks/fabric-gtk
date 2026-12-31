//! A linked identity is a read-only snapshot, never an owner profile.
use super::*;

#[derive(Clone)]
struct Panel {
    workspace: PathBuf,
    root: PathBuf,
    profile: PathBuf,
    id: String,
    name: String,
    contacts: usize,
}

pub(super) fn button(page: &Box, view: &View, book: &Book) {
    let Some(workspace) = &view.workspace else {
        return;
    };
    if !multiple_profiles() || std::env::var_os("FABRIC_DEMO").is_some() {
        return;
    }
    let panel = Panel {
        workspace: workspace.clone(),
        root: view.root.clone(),
        profile: view.path.clone(),
        id: book.id.clone(),
        name: book.name.clone(),
        contacts: book.contacts.len(),
    };
    let open = gtk::Button::builder()
        .label("Pair devices")
        .halign(Align::Start)
        .margin_top(12)
        .build();
    open.connect_clicked(move |button| {
        let dialog = adw::Dialog::builder()
            .title("Pair devices")
            .content_width(540)
            .content_height(560)
            .build();
        let layout = adw::ToolbarView::new();
        layout.add_top_bar(&adw::HeaderBar::new());
        let body = Box::new(Vertical, 0);
        body.add_css_class("body");
        let scroll = gtk::ScrolledWindow::builder()
            .child(&body)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        layout.set_content(Some(&scroll));
        dialog.set_child(Some(&layout));
        dialog.present(Some(button));
        panel.run(&body, json!({"action":"status"}));
    });
    page.append(&open);
    let hint = if book.id.is_empty() {
        "Get a read-only copy of one identity’s public card from another device."
    } else {
        "Share a read-only copy of the selected identity’s public card or get a copy from another device."
    };
    note(page, hint, "dim-label");
}

fn string<'a>(data: &'a Value, k: &str) -> &'a str {
    data[k].as_str().unwrap_or_default()
}
fn items<'a>(data: &'a Value, k: &str) -> &'a [Value] {
    data[k].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn invitation(board: &str) -> String {
    let tag: String = board
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .chars()
        .take(6)
        .collect();
    format!("Invitation {}", tag.to_ascii_uppercase())
}

impl Panel {
    async fn call(&self, input: Value) -> Result<Value, String> {
        let bin = access::binary();
        communicate(
            &[
                bin.as_os_str(),
                "pair".as_ref(),
                "--state".as_ref(),
                self.workspace.as_os_str(),
                "--profile".as_ref(),
                self.root.as_os_str(),
                "--owner-profile".as_ref(),
                self.profile.as_os_str(),
            ],
            input,
        )
        .await
    }

    fn run(&self, body: &Box, input: Value) {
        if !body.is_sensitive() {
            return;
        }
        if let Some(first) = body.first_child()
            && first.has_css_class("error")
        {
            body.remove(&first);
        }
        let busy = gtk::Spinner::builder()
            .spinning(true)
            .margin_top(12)
            .build();
        body.prepend(&busy);
        body.set_sensitive(false);
        let target = body.downgrade();
        let panel = self.clone();
        glib::spawn_future_local(async move {
            let action = string(&input, "action").to_owned();
            let mut result = panel.call(input).await;
            let mut warning = None;
            let detail = matches!(action.as_str(), "open" | "finish");
            if !detail && (result.is_ok() || action == "status") {
                if action != "status" {
                    result = panel.call(json!({"action":"status"})).await;
                }
                if let Err(e) = result {
                    warning = Some(e);
                    result = panel.call(json!({"action":"local"})).await;
                }
            }
            let Some(body) = target.upgrade() else { return };
            body.remove(&busy);
            body.set_sensitive(true);
            match result {
                Ok(value) => {
                    while let Some(child) = body.first_child() {
                        body.remove(&child);
                    }
                    if detail {
                        panel.copy_view(&body, &value);
                    } else {
                        panel.render(&body, &value, warning.as_deref(), &action);
                    }
                }
                Err(e) => {
                    if body.first_child().is_none() {
                        panel.action(&body, &body, "Retry", json!({"action":"status"}));
                    }
                    let text = if e.contains("unrecognized subcommand") {
                        "Update Fabric to a version with the pair command.".to_string()
                    } else {
                        e
                    };
                    body.prepend(
                        &gtk::Label::builder()
                            .label(text)
                            .wrap(true)
                            .xalign(0.)
                            .css_classes(["error"])
                            .build(),
                    );
                }
            }
        });
    }

    fn action(&self, body: &Box, row: &Box, label: &str, input: Value) {
        let btn = gtk::Button::builder()
            .label(label)
            .valign(Align::Center)
            .build();
        let panel = self.clone();
        let target = body.downgrade();
        btn.connect_clicked(move |btn| {
            let Some(body) = target.upgrade() else { return };
            let (heading, detail, confirm) = match string(&input, "action") {
                "forget" => ("Forget this copy?", "Remove the local encrypted copy and its keyring entry. The original identity stays on the other device.", "Forget"),
                "unlink" => ("Remove this device link?", "This removes the saved recipient from this profile. The other device can still read the copy you already shared.", "Remove"),
                _ => {
                    panel.run(&body, input.clone());
                    return;
                }
            };
            let dialog = adw::AlertDialog::builder().heading(heading).body(detail).build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("apply", confirm);
            dialog.set_response_appearance("apply", adw::ResponseAppearance::Destructive);
            dialog.set_close_response("cancel");
            let panel = panel.clone();
            let input = input.clone();
            let target = target.clone();
            dialog.connect_response(Some("apply"), move |_, _| {
                if let Some(body) = target.upgrade() {
                    panel.run(&body, input.clone());
                }
            });
            dialog.present(Some(btn));
        });
        row.append(&btn);
    }

    fn copy_view(&self, body: &Box, data: &Value) {
        let name = string(data, "name");
        let id = string(data, "id");
        note(body, "Read-only copy", "title-2");
        if let Some(issued) = data["issued"].as_i64()
            && let Ok(time) = glib::DateTime::from_unix_local(issued)
            && let Ok(when) = time.format("%x %R")
        {
            note(body, &format!("Paired {when}"), "dim-label");
        }
        note(
            body,
            "You can view this copy offline. It doesn’t sync changes or let you sign as this identity.",
            "dim-label",
        );
        let group = section(body, "Identity", None);
        let row = entry("avatar-default-symbolic", name, id);
        copy(&row, "Copy ID", id);
        copy(&row, "Copy card", string(data, "card"));
        append(&group, &row);
        let contacts = items(data, "contacts");
        if data["contacts"].is_null() {
            note(body, "The owner shared only the public card.", "dim-label");
        } else {
            let group = section(body, &format!("Saved contacts · {}", contacts.len()), None);
            for c in contacts {
                let row = entry(
                    access::icon(c["kind"].as_str()),
                    string(c, "alias"),
                    string(c, "id"),
                );
                copy(&row, "Copy ID", string(c, "id"));
                append(&group, &row);
            }
        }
        let buttons = Box::new(Horizontal, 6);
        buttons.set_margin_top(16);
        self.action(body, &buttons, "Close copy", json!({"action":"status"}));
        body.append(&buttons);
    }

    fn render(&self, body: &Box, data: &Value, warning: Option<&str>, action: &str) {
        let top = Box::new(Horizontal, 8);
        let title = match data["circle"].as_str() {
            Some(circle) if !circle.is_empty() => format!("{} · {circle}", string(data, "device")),
            _ => string(data, "device").to_owned(),
        };
        let title = label(&title, "title-2");
        title.set_hexpand(true);
        top.append(&title);
        self.action(body, &top, "Refresh", json!({"action":"status"}));
        body.append(&top);
        note(
            body,
            "Pairing copies one public identity card. Contacts are optional. You can view the copy offline, but it won’t sync changes or let you sign as that identity.",
            "dim-label",
        );
        if let Some(w) = warning {
            note(body, w, "warning");
        }
        if action == "approve" {
            note(
                body,
                "Approved. Choose Finish pairing on the other device.",
                "success",
            );
        }
        if !items(data, "links").is_empty() {
            let group = section(body, "Read-only copies", None);
            for link in items(data, "links") {
                let row = entry(
                    "changes-prevent-symbolic",
                    string(link, "device"),
                    &format!("Encrypted copy · {:.8}", string(link, "key")),
                );
                self.action(
                    body,
                    &row,
                    "Open",
                    json!({"action":"open","key":link["key"]}),
                );
                self.action(
                    body,
                    &row,
                    "Forget",
                    json!({"action":"forget","key":link["key"]}),
                );
                append(&group, &row);
            }
        }
        let mut approved = items(data, "approved")
            .iter()
            .filter(|a| a["account"] == self.id)
            .peekable();
        if approved.peek().is_some() {
            let group = section(body, &format!("Approved by {}", self.name), None);
            for a in approved {
                let kind = if a["contacts"] == true {
                    "Card and contacts"
                } else {
                    "Card only"
                };
                let detail = format!(
                    "{kind} · {} · {}",
                    invitation(string(a, "board")),
                    string(a, "peer")
                );
                let row = entry("computer-symbolic", string(a, "device"), &detail);
                self.action(
                    body,
                    &row,
                    "Remove link",
                    json!({"action":"unlink","account":self.id,"board":a["board"]}),
                );
                append(&group, &row);
            }
        }
        if warning.is_some() {
            return;
        }
        if data["invite"].is_string() {
            note(body, &invitation(string(data, "invite")), "title-3");
            note(
                body,
                "On the other device open Identities → Pair devices and request a copy. Refresh here to review the request. Invitations last ten minutes.",
                "dim-label",
            );
            if data["account"] != self.id {
                note(
                    body,
                    "Switch back to the inviting identity to approve.",
                    "warning",
                );
            } else {
                for req in items(data, "requests") {
                    let group = section(
                        body,
                        &format!("Request from {}", string(req, "device")),
                        None,
                    );
                    let row = entry(
                        "computer-symbolic",
                        string(req, "device"),
                        string(req, "peer"),
                    );
                    append(&group, &row);
                    note(
                        body,
                        &format!(
                            "The other device keeps {}’s card and any contacts you share even if you remove the link. Only enter the code displayed on your own device.",
                            self.name
                        ),
                        "warning",
                    );
                    let include = gtk::CheckButton::with_label(&format!(
                        "Include all contacts ({}) and their local names",
                        self.contacts
                    ));
                    if self.contacts > 0 {
                        include.set_tooltip_text(Some(
                            "Includes IDs, local names, categories and verification times.",
                        ));
                        include.set_margin_top(10);
                        body.append(&include);
                    }
                    let fields = gtk::ListBox::builder()
                        .selection_mode(gtk::SelectionMode::None)
                        .css_classes(["boxed-list"])
                        .margin_top(12)
                        .build();
                    let code = field(&fields, "Code from the other device");
                    body.append(&fields);
                    let approve = gtk::Button::builder()
                        .label("Approve copy")
                        .css_classes(["suggested-action"])
                        .margin_top(8)
                        .halign(Align::End)
                        .build();
                    let target = body.downgrade();
                    let panel = self.clone();
                    let input = json!({"action":"approve","account":self.id,"board":data["invite"],"peer":req["peer"],"recipient":req["recipient"]});
                    approve.connect_clicked(move |_| {
                        if let Some(body) = target.upgrade() {
                            let mut req = input.clone();
                            req["code"] = json!(code.text().as_str());
                            if include.is_active() {
                                req["contact_count"] = json!(panel.contacts);
                            }
                            panel.run(&body, req);
                        }
                    });
                    body.append(&approve);
                }
            }
            let row = Box::new(Horizontal, 6);
            row.set_margin_top(10);
            self.action(
                body,
                &row,
                "Close invitation",
                json!({"action":"close","board":data["invite"]}),
            );
            body.append(&row);
        } else if !self.id.is_empty() {
            let group = section(body, "Share from this device", None);
            let row = entry("avatar-default-symbolic", &self.name, &self.id);
            self.action(
                body,
                &row,
                "Start pairing",
                json!({"action":"invite","account":self.id}),
            );
            append(&group, &row);
            note(
                body,
                "Show this device in the circle for ten minutes. Your card stays private until you approve a request.",
                "dim-label",
            );
        }
        if let Some(device) = data["pending"].as_str() {
            note(body, &format!("Request sent to {device}"), "title-3");
            let row = Box::new(Horizontal, 6);
            row.set_margin_top(12);
            if let Some(code) = data["code"].as_str() {
                let grouped = code
                    .chars()
                    .collect::<Vec<_>>()
                    .chunks(4)
                    .map(|c| c.iter().collect::<String>())
                    .collect::<Vec<_>>()
                    .join(" ");
                note(body, &grouped, "title-1");
                note(
                    body,
                    "Enter this code on the original device after refreshing its pairing window. Then finish here.",
                    "dim-label",
                );
                self.action(body, &row, "Finish pairing", json!({"action":"finish"}));
            } else {
                note(
                    body,
                    "Invitation expired. Cancel and request a new copy.",
                    "warning",
                );
            }
            self.action(body, &row, "Cancel request", json!({"action":"cancel"}));
            body.append(&row);
        } else {
            let group = section(body, "Get a copy from another device", None);
            if items(data, "available").is_empty() {
                append(
                    &group,
                    &entry(
                        "network-wireless-symbolic",
                        "No invitations yet",
                        "Start pairing on the original device, then refresh here.",
                    ),
                );
            }
            for offer in items(data, "available") {
                let row = entry(
                    "computer-symbolic",
                    string(offer, "device"),
                    &invitation(string(offer, "board")),
                );
                self.action(
                    body,
                    &row,
                    "Request copy",
                    json!({"action":"request","host":offer["host"],"board":offer["board"]}),
                );
                append(&group, &row);
            }
            note(
                body,
                "Your desktop keyring stores the key to open the encrypted copy.",
                "dim-label",
            );
        }
    }
}
