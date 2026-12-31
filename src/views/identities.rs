//! Fabric owns account keys and the local signed contact book. Scoped
//! deployment actions are separate from contact verification.
use super::*;
use gtk::{gio, glib};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Book {
    name: String,
    id: String,
    card: String,
    contacts: Vec<Contact>,
    remaining: Vec<Resource>,
    lab: bool,
    notice: String,
}
#[derive(Deserialize)]
struct Contact {
    kind: Option<String>,
    alias: String,
    id: String,
    #[serde(default)]
    resources: Vec<Resource>,
}
#[derive(Deserialize)]
struct Resource {
    name: String,
    detail: String,
    actions: Vec<Action>,
}
#[derive(Deserialize)]
struct Action {
    label: String,
    action: String,
    confirm: Option<String>,
}

async fn request(input: Value) -> Result<Book, String> {
    let helper = std::env::var_os("IOA_PEOPLE_HELPER");
    let profile = std::env::var_os("IOA_PEOPLE_PROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| glib::user_data_dir().join("ioa-people"));
    if std::env::var_os("FABRIC_DEMO").is_some() && std::env::var_os("IOA_PEOPLE_PROFILE").is_none()
    {
        return Err("Use the separate People demo for disposable profiles.".into());
    }
    let bin = access::binary();
    let args: Vec<&std::ffi::OsStr> = match &helper {
        Some(custom) => vec![custom, profile.as_os_str()],
        None => vec![
            bin.as_os_str(),
            "identity".as_ref(),
            "--profile".as_ref(),
            profile.as_os_str(),
        ],
    };
    let proc = gio::Subprocess::newv(
        &args,
        gio::SubprocessFlags::STDIN_PIPE
            | gio::SubprocessFlags::STDOUT_PIPE
            | gio::SubprocessFlags::STDERR_PIPE,
    )
    .map_err(|_| {
        "Install Fabric with identity support or set FABRIC_BIN to the current binary.".to_owned()
    })?;
    let (out, err) = proc
        .communicate_utf8_future(Some(input.to_string()))
        .await
        .map_err(|e| e.to_string())?;
    if !proc.is_successful() {
        return Err(err.unwrap_or_default().trim().chars().take(400).collect());
    }
    serde_json::from_str(&out.unwrap_or_default()).map_err(|e| e.to_string())
}

fn note(body: &Box, text: &str, class: &str) {
    let l = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .xalign(0.)
        .margin_top(10)
        .selectable(true)
        .build();
    l.add_css_class(class);
    body.append(&l);
}

fn submit(body: &Box, input: Value) {
    if let Some(msg) = body.first_child()
        && msg.has_css_class("error")
    {
        body.remove(&msg);
    }
    let busy = gtk::Spinner::builder()
        .spinning(true)
        .margin_top(18)
        .build();
    body.prepend(&busy);
    body.set_sensitive(false);
    let body = body.clone();
    glib::spawn_future_local(async move {
        let result = request(input).await;
        body.set_sensitive(true);
        body.remove(&busy);
        match result {
            Ok(book) => {
                while let Some(child) = body.first_child() {
                    body.remove(&child);
                }
                render(&body, book);
            }
            Err(e) => {
                let msg = gtk::Label::builder()
                    .label(&e)
                    .wrap(true)
                    .xalign(0.)
                    .margin_top(12)
                    .css_classes(["error"])
                    .build();
                body.prepend(&msg);
            }
        }
    });
}

pub(super) fn show(body: &Box) {
    submit(body, json!({"action":"show"}))
}

fn copy(row: &Box, title: &str, text: &str) {
    let button = gtk::Button::builder()
        .label(title)
        .valign(Align::Center)
        .build();
    let text = text.to_owned();
    button.connect_clicked(move |button| button.clipboard().set_text(&text));
    row.append(&button);
}

fn action(body: &Box, row: &Box, id: &str, alias: &str, a: Action) {
    let btn = gtk::Button::builder()
        .label(&a.label)
        .valign(Align::Center)
        .build();
    let body = body.downgrade();
    let input = json!({"action":a.action,"id":id});
    let title = format!("{} · {}", alias, a.label);
    btn.connect_clicked(move |_| {
        let Some(body) = body.upgrade() else { return };
        if let Some(detail) = &a.confirm {
            let dialog = adw::AlertDialog::builder()
                .heading(&title)
                .body(detail)
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("apply", &a.label);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            let target = body.downgrade();
            let input = input.clone();
            dialog.connect_response(Some("apply"), move |_, _| {
                if let Some(body) = target.upgrade() {
                    submit(&body, input.clone());
                }
            });
            dialog.present(Some(&body));
        } else {
            submit(&body, input.clone());
        }
    });
    row.append(&btn);
}

fn field(group: &gtk::ListBox, title: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(title).build();
    group.append(&row);
    row
}

fn form(body: &Box, page: &Box, create: bool) {
    let group = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .margin_top(12)
        .build();
    let name = field(
        &group,
        if create {
            "Your display name"
        } else {
            "Local name"
        },
    );
    let kind = access::kinds(None);
    if !create && std::env::var_os("IOA_PEOPLE_HELPER").is_none() {
        group.append(&kind);
    }
    let fields = (!create).then(|| {
        (
            field(&group, "Paste public card"),
            field(&group, "Full ID from a separate trusted channel"),
        )
    });
    body.append(&group);
    let btn = gtk::Button::builder()
        .label(if create {
            "Create local account"
        } else {
            "Verify and save"
        })
        .halign(Align::End)
        .margin_top(10)
        .css_classes(["suggested-action"])
        .build();
    let target = page.downgrade();
    btn.connect_clicked(move |_| {
        if let Some(body) = target.upgrade() {
            let input = if let Some((card, id)) = &fields {
                json!({
                    "action": "verify",
                    "alias": name.text().as_str(),
                    "kind": access::kind(&kind),
                    "card": card.text().as_str(),
                    "confirmed": id.text().as_str()
                })
            } else {
                json!({"action":"create","name":name.text().as_str()})
            };
            submit(&body, input);
        }
    });
    body.append(&btn);
}

fn render(body: &Box, book: Book) {
    if book.id.is_empty() {
        note(body, "Create a private address book", "title-2");
        note(
            body,
            "Test accounts only. Keys and contacts are stored locally in plaintext. This profile has no recovery or device sync.",
            "dim-label",
        );
        form(body, body, true);
        return;
    }
    if book.lab {
        note(
            body,
            "Temporary hosting lab · All data disappears when you quit",
            "warning",
        );
    }
    let me = section(body, "My identity", None);
    let row = entry("avatar-default-symbolic", &book.name, &book.id);
    copy(&row, "Copy ID", &book.id);
    copy(&row, "Copy card", &book.card);
    append(&me, &row);
    if !book.notice.is_empty() {
        note(body, &book.notice, "success");
    }
    let add = gtk::ToggleButton::with_label("Add contact");
    let people = section(body, "Verified contacts", Some(add.clone().upcast()));
    let form_box = Box::new(Vertical, 0);
    form(&form_box, body, false);
    add.bind_property("active", &form_box, "visible")
        .sync_create()
        .build();
    body.insert_child_after(&form_box, people.prev_sibling().as_ref());
    if book.contacts.is_empty() {
        add.set_active(true);
        append(
            &people,
            &entry(
                "system-users-symbolic",
                "No verified contacts",
                "Verify a full ID before sharing anything.",
            ),
        );
    }
    for c in book.contacts {
        let row = entry(access::icon(c.kind.as_deref()), &c.alias, &c.id);
        if let Some(kind) = &c.kind {
            badge(&row, kind, "accent");
        }
        copy(&row, "Copy ID", &c.id);
        action(
            body,
            &row,
            &c.id,
            &c.alias,
            Action {
                label: "Forget".into(),
                action: "forget".into(),
                confirm: Some(
                    "Remove this verification? Existing grants and messages are unaffected.".into(),
                ),
            },
        );
        append(&people, &row);
        for resource in c.resources {
            let row = entry("", &resource.name, &resource.detail);
            row.set_margin_start(28);
            for a in resource.actions {
                action(body, &row, &c.id, &c.alias, a);
            }
            append(&people, &row);
        }
    }
    if !book.remaining.is_empty() {
        let group = section(body, "Access without a verified contact", None);
        for grant in book.remaining {
            let row = entry("dialog-warning-symbolic", &grant.name, &grant.detail);
            copy(&row, "Copy ID", &grant.detail);
            for a in grant.actions {
                action(body, &row, &grant.detail, &grant.name, a);
            }
            append(&group, &row);
        }
    }
    note(
        body,
        "Verification saves a contact on this device. It grants no access and does not allow direct messages.",
        "dim-label",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn find(root: &gtk::Widget, text: &str) -> Option<gtk::Button> {
        if let Some(button) = root.downcast_ref::<gtk::Button>()
            && button.label().as_deref() == Some(text)
        {
            return Some(button.clone());
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            if let Some(found) = find(&widget, text) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }

    fn fill(root: &gtk::Widget, title: &str, text: &str) -> bool {
        if let Some(field) = root.downcast_ref::<adw::EntryRow>()
            && field.title() == title
        {
            field.set_text(text);
            return true;
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            if fill(&widget, title, text) {
                return true;
            }
            child = widget.next_sibling();
        }
        false
    }

    fn wait(body: &Box, window: &adw::Window) {
        let deadline = Instant::now() + Duration::from_secs(35);
        while !body.is_sensitive() || window.visible_dialog().is_some() {
            glib::MainContext::default().iteration(false);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn combo(root: &gtk::Widget, title: &str, index: u32) -> bool {
        if let Some(row) = root.downcast_ref::<adw::ComboRow>()
            && row.title() == title
        {
            row.set_selected(index);
            return true;
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            if combo(&widget, title, index) {
                return true;
            }
            child = widget.next_sibling();
        }
        false
    }

    fn secret(root: &gtk::Widget) -> bool {
        if let Some(row) = root.downcast_ref::<adw::PasswordEntryRow>() {
            row.set_text("temporary test");
            return true;
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            if secret(&widget) {
                return true;
            }
            child = widget.next_sibling();
        }
        false
    }

    #[test]
    #[ignore = "requires a Fabric binary with grant inventory and a GTK display"]
    fn grants_by_key_and_by_resource() {
        use std::process::Command;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let state = dir.join("node");
        let pass = dir.join("pass");
        let proof = dir.join("grant.cbor");
        std::fs::write(&pass, "temporary test").unwrap();
        let run = |args: &[&str]| {
            let output = Command::new(access::binary()).args(args).output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        };
        run(&[
            "circle",
            "--state",
            state.to_str().unwrap(),
            "--passphrase-file",
            pass.to_str().unwrap(),
            "init",
            "--name",
            "lab",
            "--device",
            "owner",
            "--listen",
            "/ip4/127.0.0.1/tcp/0",
        ]);
        let did = run(&["device", "--state", dir.join("worker").to_str().unwrap()]);
        let grants = || -> Value {
            serde_json::from_str(&run(&[
                "circle",
                "grant",
                "list",
                "--json",
                "--state",
                state.to_str().unwrap(),
            ]))
            .unwrap()
        };
        adw::init().unwrap();
        let body = Box::new(Vertical, 0);
        let window = adw::Window::builder()
            .content(&body)
            .default_width(760)
            .default_height(820)
            .build();
        window.present();
        let show = |resource: Option<&str>| {
            access::load(&body, state.clone(), resource.map(String::from));
            wait(&body, &window);
        };
        show(None);
        find(body.upcast_ref(), "Issue grant")
            .unwrap()
            .emit_clicked();
        let dialog = window.visible_dialog().unwrap();
        let root = dialog.upcast_ref();
        assert!(fill(root, "Recipient did:key", did.trim()));
        assert!(fill(root, "Local label", "Research assistant"));
        assert!(combo(root, "Local category", 2));
        assert!(fill(
            root,
            "Exact subject:name or bucket:ID",
            "subject:reports"
        ));
        assert!(fill(
            root,
            "New proof file (absolute path)",
            proof.to_str().unwrap()
        ));
        assert!(secret(root));
        find(root, "Issue").unwrap().emit_clicked();
        wait(&body, &window);
        if let Some(msg) = body.first_child().and_downcast::<gtk::Label>() {
            assert!(!msg.has_css_class("error"), "{}", msg.label());
        }
        assert!(proof.is_file());
        assert_eq!(grants()["grants"][0]["kind"], "agent");
        assert_eq!(grants()["grants"][0]["audience"], did.trim());
        show(Some("subject:other"));
        assert!(find(body.upcast_ref(), "Revoke").is_none());
        show(Some("subject:reports"));
        find(body.upcast_ref(), "Revoke").unwrap().emit_clicked();
        let dialog = window.visible_dialog().unwrap();
        assert!(secret(dialog.upcast_ref()));
        find(dialog.upcast_ref(), "Revoke").unwrap().emit_clicked();
        wait(&body, &window);
        assert_eq!(grants()["grants"][0]["status"], "revoked");
        show(None);
        assert!(find(body.upcast_ref(), "Revoke").is_none());
        // Device-issued workers use their admission instead of the circle passphrase.
        run(&[
            "circle",
            "--state",
            state.to_str().unwrap(),
            "grant",
            "new",
            "--device",
            "--identity-kind",
            "service",
            "--label",
            "Index worker",
            "--res",
            "subject:jobs",
            "--out",
            dir.join("worker.key").to_str().unwrap(),
        ]);
        show(Some("subject:jobs"));
        find(body.upcast_ref(), "Revoke").unwrap().emit_clicked();
        let dialog = window.visible_dialog().unwrap();
        assert!(!secret(dialog.upcast_ref()));
        find(dialog.upcast_ref(), "Revoke").unwrap().emit_clicked();
        wait(&body, &window);
        assert_eq!(grants()["grants"][1]["status"], "revoked");
        window.close();
    }

    #[test]
    #[ignore = "requires Fabric identity support, a new IOA_PEOPLE_PROFILE and a GTK display"]
    fn standalone_people() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let profile = PathBuf::from(std::env::var_os("IOA_PEOPLE_PROFILE").unwrap());
        assert!(!profile.exists());
        let dir = tempfile::tempdir().unwrap();
        let mut command = if let Some(helper) = std::env::var_os("IOA_PEOPLE_HELPER") {
            Command::new(helper)
        } else {
            let mut cmd = Command::new(access::binary());
            cmd.args(["identity", "--profile"]);
            cmd
        };
        let mut child = command
            .arg(dir.path().join("guest"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(br#"{"action":"create","name":"Morgan"}"#)
            .unwrap();
        let friend: Book =
            serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
        adw::init().unwrap();
        let body = Box::new(Vertical, 0);
        let window = adw::Window::builder().content(&body).build();
        window.present();
        show(&body);
        wait(&body, &window);
        assert!(fill(body.upcast_ref(), "Your display name", "Sam"));
        find(body.upcast_ref(), "Create local account")
            .unwrap()
            .emit_clicked();
        wait(&body, &window);
        assert!(fill(body.upcast_ref(), "Local name", "Friend"));
        assert!(fill(body.upcast_ref(), "Paste public card", &friend.card));
        if std::env::var_os("IOA_PEOPLE_HELPER").is_none() {
            assert!(combo(body.upcast_ref(), "Local category", 2));
        }
        let confirm = "Full ID from a separate trusted channel";
        for id in ["bad", friend.id.as_str()] {
            assert!(fill(body.upcast_ref(), confirm, id));
            find(body.upcast_ref(), "Verify and save")
                .unwrap()
                .emit_clicked();
            wait(&body, &window);
            if id == "bad" {
                assert!(
                    body.first_child()
                        .unwrap()
                        .downcast::<gtk::Label>()
                        .unwrap()
                        .label()
                        .contains("do not match")
                );
            }
            assert_eq!(find(body.upcast_ref(), "Forget").is_some(), id != "bad");
        }
        show(&body);
        wait(&body, &window);
        find(body.upcast_ref(), "Forget").unwrap().emit_clicked();
        let dialog = window.visible_dialog().unwrap();
        find(dialog.upcast_ref(), "Forget").unwrap().emit_clicked();
        wait(&body, &window);
        assert!(find(body.upcast_ref(), "Forget").is_none());
        assert!(find(body.upcast_ref(), "Add contact").is_some());
        window.close();
    }

    #[test]
    #[ignore = "requires a disposable hosting fixture and a GTK display"]
    fn people_hosting() {
        assert_eq!(std::env::var("FABRIC_DEMO").as_deref(), Ok("1"));
        adw::init().unwrap();
        let body = Box::new(Vertical, 0);
        let window = adw::Window::builder()
            .content(&body)
            .default_width(730)
            .default_height(800)
            .build();
        window.present();
        show(&body);
        let ready = || {
            wait(&body, &window);
            if let Some(msg) = body.first_child().and_downcast::<gtk::Label>() {
                assert!(!msg.has_css_class("error"), "{}", msg.label());
            }
        };
        ready();
        for label in [
            "Share", "Fetch", "Host", "Send", "Collect", "Forget", "Stop", "Withdraw",
        ] {
            find(body.upcast_ref(), label)
                .unwrap_or_else(|| panic!("missing {label}"))
                .emit_clicked();
            if let Some(dialog) = window.visible_dialog() {
                find(dialog.upcast_ref(), label).unwrap().emit_clicked();
            }
            ready();
        }
        window.close();
    }
}
