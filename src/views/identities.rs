//! Fabric owns account keys and the local signed contact book. Scoped
//! deployment actions are separate from contact verification.
mod pairing;
#[cfg(test)]
mod pairing_test;
use super::*;
use gtk::{gio, glib};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    rc::Rc,
};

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

// Only this panel remembers the selection. Buttons capture their own profile
// path so a later switch cannot redirect a pending verification or removal.
#[derive(Clone, Default)]
pub(crate) struct IdentitySession {
    selected: Rc<RefCell<Option<PathBuf>>>,
}

impl IdentitySession {
    #[cfg(test)]
    fn show(&self, body: &Box) {
        self.show_for(body, None);
    }

    pub(super) fn show_for(&self, body: &Box, workspace: Option<&Path>) {
        if std::env::var_os("FABRIC_DEMO").is_some()
            && std::env::var_os("IOA_PEOPLE_PROFILE").is_none()
        {
            note(
                body,
                "Use the separate People demo for disposable profiles.",
                "error",
            );
            return;
        }
        let root = std::env::var_os("IOA_PEOPLE_PROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| glib::user_data_dir().join("ioa-people"));
        let path = self
            .selected
            .borrow()
            .clone()
            .unwrap_or_else(|| root.clone());
        let view = View {
            workspace: workspace.map(Path::to_path_buf),
            root,
            path,
            session: self.clone(),
            choices: Rc::default(),
        };
        submit(body, &view, json!({"action":"show"}));
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Choice {
    name: String,
    id: String,
}

#[derive(Clone)]
struct View {
    workspace: Option<PathBuf>,
    root: PathBuf,
    path: PathBuf,
    session: IdentitySession,
    choices: Rc<RefCell<BTreeMap<PathBuf, Choice>>>,
}

impl View {
    fn at(&self, path: PathBuf) -> Self {
        Self {
            path,
            ..self.clone()
        }
    }

    // Use the original profile in place. Display names and cards never
    // determine paths. Ignore unrelated folders and links.
    fn paths(&self) -> std::io::Result<Vec<PathBuf>> {
        let mut paths = vec![self.root.clone()];
        let meta = self.root.symlink_metadata()?;
        if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
            return Err(std::io::Error::other(
                "Use a private identity directory (0700)",
            ));
        }
        for item in self.root.read_dir()? {
            let item = item?;
            if item
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("profile-"))
                .is_some_and(glib::uuid_string_is_valid)
                && item.file_type()?.is_dir()
            {
                paths.push(item.path());
            }
        }
        Ok(paths)
    }

    // Only retain names and IDs for other profiles. A damaged book should
    // never prevent switching to a healthy one.
    async fn discover(&self) -> Result<(), String> {
        let mut status = Ok(());
        for path in self.paths().map_err(|e| e.to_string())? {
            if path == self.path {
                continue;
            }
            match request::<Choice>(&path, json!({"action":"show"})).await {
                Ok(choice) if !choice.id.is_empty() => {
                    self.choices.borrow_mut().insert(path, choice);
                }
                Ok(_) => (),
                Err(e) => status = Err(e),
            }
        }
        status
    }

    async fn run(&self, input: Value) -> Result<Book, String> {
        if !multiple_profiles() {
            return request(&self.path, input).await;
        }
        let expected = self.choices.borrow().get(&self.path).map(|c| c.id.clone());
        let changed = "This local identity changed or is missing. Reload Identities.";
        // Catch a profile restored or replaced while a form was open.
        // The CLI still owns all key and signed-book operations.
        if matches!(input["action"].as_str(), Some("verify" | "forget")) {
            let current: Choice = request(&self.path, json!({"action":"show"})).await?;
            if expected.as_ref() != Some(&current.id) {
                return Err(changed.into());
            }
        }
        let book: Book = request(&self.path, input).await?;
        if expected.is_some_and(|id| id != book.id)
            || (book.id.is_empty() && self.path != self.root)
        {
            return Err(changed.into());
        }
        if !book.id.is_empty() {
            self.choices.borrow_mut().insert(
                self.path.clone(),
                Choice {
                    name: book.name.clone(),
                    id: book.id.clone(),
                },
            );
        }
        Ok(book)
    }
}

fn multiple_profiles() -> bool {
    std::env::var_os("IOA_PEOPLE_HELPER").is_none()
}

async fn request<T: serde::de::DeserializeOwned>(
    profile: &Path,
    input: Value,
) -> Result<T, String> {
    let helper = std::env::var_os("IOA_PEOPLE_HELPER");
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
    communicate(&args, input).await
}

async fn communicate<T: serde::de::DeserializeOwned>(
    args: &[&std::ffi::OsStr],
    input: Value,
) -> Result<T, String> {
    let proc = gio::Subprocess::newv(
        args,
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

fn submit(body: &Box, view: &View, input: Value) {
    if !body.is_sensitive() {
        return;
    }
    let view = view.clone();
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
        let initial = input["action"] == "show" && view.choices.borrow().is_empty();
        let result = view.run(input).await;
        let warning = if initial && multiple_profiles() && view.root.exists() {
            view.discover().await.err()
        } else {
            None
        };
        body.set_sensitive(true);
        body.remove(&busy);
        match result {
            Ok(book) => {
                while let Some(child) = body.first_child() {
                    body.remove(&child);
                }
                if body.root().is_some() {
                    view.session.selected.replace(Some(view.path.clone()));
                }
                render(&body, &view, book);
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
                if initial && !view.choices.borrow().is_empty() {
                    let group = section(&body, "Other identities", None);
                    switches(&body, &group, &view);
                }
            }
        }
        if let Some(error) = warning {
            note(
                &body,
                &format!("Some identities could not be loaded. {error}"),
                "warning",
            );
        }
    });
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

fn action(body: &Box, view: &View, row: &Box, id: &str, alias: &str, a: Action) {
    let btn = gtk::Button::builder()
        .label(&a.label)
        .valign(Align::Center)
        .build();
    let body = body.downgrade();
    let view = view.clone();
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
            let view = view.clone();
            dialog.connect_response(Some("apply"), move |_, _| {
                if let Some(body) = target.upgrade() {
                    submit(&body, &view, input.clone());
                }
            });
            dialog.present(Some(&body));
        } else {
            submit(&body, &view, input.clone());
        }
    });
    row.append(&btn);
}

fn field(group: &gtk::ListBox, title: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(title).build();
    group.append(&row);
    row
}

fn form(body: &Box, page: &Box, view: &View, create: bool) {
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
    if !create && multiple_profiles() {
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
    let view = view.clone();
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
            submit(&body, &view, input);
        }
    });
    body.append(&btn);
}

fn switches(body: &Box, group: &Box, view: &View) {
    for (path, choice) in view.choices.borrow().iter() {
        if path == &view.path {
            continue;
        }
        let row = entry("avatar-default-symbolic", &choice.name, &choice.id);
        let switch = gtk::Button::builder()
            .label("Switch")
            .valign(Align::Center)
            .build();
        let target = body.downgrade();
        let other = view.at(path.clone());
        switch.connect_clicked(move |_| {
            if let Some(body) = target.upgrade() {
                submit(&body, &other, json!({"action":"show"}));
            }
        });
        row.append(&switch);
        append(group, &row);
    }
}

fn identities(body: &Box, view: &View, book: &Book) {
    let multiple = multiple_profiles();
    let new = gtk::ToggleButton::with_label("New identity");
    let group = section(
        body,
        if multiple {
            "My identities"
        } else {
            "My identity"
        },
        multiple.then(|| new.clone().upcast()),
    );
    let row = entry("avatar-default-symbolic", &book.name, &book.id);
    if view.choices.borrow().len() > 1 {
        badge(&row, "Selected", "accent");
    }
    copy(&row, "Copy ID", &book.id);
    copy(&row, "Copy card", &book.card);
    append(&group, &row);
    if !multiple {
        return;
    }
    switches(body, &group, view);
    let create = Box::new(Vertical, 0);
    note(
        &create,
        "Test accounts only. Each identity has separate keys and contacts, stored in plaintext without recovery or device sync.",
        "dim-label",
    );
    let path = view
        .root
        .join(format!("profile-{}", glib::uuid_string_random()));
    form(&create, body, &view.at(path), true);
    new.bind_property("active", &create, "visible")
        .sync_create()
        .build();
    body.append(&create);
    if view.choices.borrow().len() > 1 {
        note(
            body,
            "Switching changes your card and verified contacts. Local grants belong to the selected circle.",
            "dim-label",
        );
    }
}

fn render(body: &Box, view: &View, book: Book) {
    if book.id.is_empty() {
        if !view.choices.borrow().is_empty() {
            let group = section(body, "My identities", None);
            switches(body, &group, view);
        }
        pairing::button(body, view, &book);
        note(body, "Create a local identity", "title-2");
        note(
            body,
            "Test accounts only. Keys and contacts are stored locally in plaintext. This profile has no recovery or device sync.",
            "dim-label",
        );
        form(body, body, view, true);
        return;
    }
    if book.lab {
        note(
            body,
            "Temporary hosting lab · All data disappears when you quit",
            "warning",
        );
    }
    identities(body, view, &book);
    pairing::button(body, view, &book);
    if !book.notice.is_empty() {
        note(body, &book.notice, "success");
    }
    let add = gtk::ToggleButton::with_label("Add contact");
    let title = if view.choices.borrow().len() > 1 {
        format!("Verified contacts · {} · {:.8}", book.name, book.id)
    } else {
        "Verified contacts".to_owned()
    };
    let people = section(body, &title, Some(add.clone().upcast()));
    let form_box = Box::new(Vertical, 0);
    form(&form_box, body, view, false);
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
            view,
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
                action(body, view, &row, &c.id, &c.alias, a);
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
                action(body, view, &row, &grant.detail, &grant.name, a);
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

    pub(super) fn find(root: &gtk::Widget, text: &str) -> Option<gtk::Button> {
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

    pub(super) fn fill(root: &gtk::Widget, title: &str, text: &str) -> bool {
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
        IdentitySession::default().show(&body);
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
        IdentitySession::default().show(&body);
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
    #[ignore = "requires Fabric, a new IOA_PEOPLE_PROFILE and a disposable GTK display and clipboard"]
    fn local_identities() {
        let root = PathBuf::from(std::env::var_os("IOA_PEOPLE_PROFILE").unwrap());
        assert!(!root.exists() && multiple_profiles());
        adw::init().unwrap();
        let context = glib::MainContext::default();
        // A pre-existing profile from before the switcher was introduced.
        let first: Book = context
            .block_on(request(&root, json!({"action":"create", "name":"Sam"})))
            .unwrap();
        let window = adw::Window::builder()
            .default_width(760)
            .default_height(820)
            .build();
        let body = Box::new(Vertical, 0);
        window.set_content(Some(&body));
        window.present();
        let session = IdentitySession::default();
        let reload = |session: &IdentitySession| {
            session.show(&body);
            wait(&body, &window);
        };
        let click = |title: &str| {
            find(body.upcast_ref(), title)
                .unwrap_or_else(|| panic!("missing {title}"))
                .emit_clicked();
            wait(&body, &window);
        };
        let copy = |title: &str| {
            click(title);
            context
                .block_on(body.clipboard().read_text_future())
                .unwrap()
                .unwrap()
                .to_string()
        };
        let verify = |card: &str, id: &str| {
            assert!(fill(body.upcast_ref(), "Local name", "Other Sam"));
            assert!(fill(body.upcast_ref(), "Paste public card", card));
            assert!(fill(
                body.upcast_ref(),
                "Full ID from a separate trusted channel",
                id
            ));
            click("Verify and save");
            assert!(find(body.upcast_ref(), "Forget").is_some());
        };
        reload(&session);
        assert_eq!(copy("Copy ID"), first.id);
        assert_eq!(copy("Copy card"), first.card);
        click("New identity");
        assert!(fill(body.upcast_ref(), "Your display name", "Sam"));
        click("Create local account");
        let second_id = copy("Copy ID");
        let second_card = copy("Copy card");
        assert_ne!(second_id, first.id);
        let second = session.selected.borrow().clone().unwrap();
        assert_eq!(second.parent(), Some(root.as_path()));
        verify(&first.card, &first.id);
        reload(&session);
        assert_eq!(copy("Copy ID"), second_id);
        click("Switch");
        assert_eq!(copy("Copy ID"), first.id);
        assert!(find(body.upcast_ref(), "Forget").is_none());
        verify(&second_card, &second_id);
        click("Switch");
        assert_eq!(copy("Copy ID"), second_id);
        find(body.upcast_ref(), "Forget").unwrap().emit_clicked();
        let dialog = window.visible_dialog().unwrap();
        find(dialog.upcast_ref(), "Forget").unwrap().emit_clicked();
        wait(&body, &window);
        assert!(find(body.upcast_ref(), "Forget").is_none());

        // A new session starts at the original profile with its own book.
        reload(&IdentitySession::default());
        assert_eq!(copy("Copy ID"), first.id);
        assert!(find(body.upcast_ref(), "Forget").is_some());
        click("Switch");
        assert_eq!(copy("Copy ID"), second_id);
        assert!(find(body.upcast_ref(), "Forget").is_none());

        // A replacement at the same path must not receive the stale form.
        let moved = root.join("moved");
        std::fs::rename(&second, &moved).unwrap();
        let _: Book = context
            .block_on(request(&second, json!({"action":"create","name":"Sam"})))
            .unwrap();
        assert!(fill(body.upcast_ref(), "Local name", "Other Sam"));
        assert!(fill(body.upcast_ref(), "Paste public card", &first.card));
        assert!(fill(
            body.upcast_ref(),
            "Full ID from a separate trusted channel",
            &first.id
        ));
        click("Verify and save");
        assert!(body.first_child().unwrap().has_css_class("error"));
        assert!(!second.join("identity").exists());
        std::fs::rename(&second, root.join("replacement")).unwrap();
        std::fs::rename(&moved, &second).unwrap();

        // A damaged book doesn't hide the other account or silently switch.
        std::fs::write(root.join("identity/contacts.json"), b"broken").unwrap();
        while let Some(child) = body.first_child() {
            body.remove(&child);
        }
        reload(&IdentitySession::default());
        assert!(find(body.upcast_ref(), "Copy card").is_none());
        click("Switch");
        assert_eq!(copy("Copy ID"), second_id);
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
        IdentitySession::default().show(&body);
        let ready = || {
            wait(&body, &window);
            if let Some(msg) = body.first_child().and_downcast::<gtk::Label>() {
                assert!(!msg.has_css_class("error"), "{}", msg.label());
            }
        };
        ready();
        assert!(find(body.upcast_ref(), "New identity").is_none());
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
