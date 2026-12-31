use super::tests::{fill, find};
use super::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires Fabric with pairing, disposable GTK display and isolated Secret Service"]
fn pairing_dialog() {
    use std::{
        fs,
        process::{Child, Command},
    };
    struct Running(Child);
    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let owner = tmp.path().join("owner");
    let reader = tmp.path().join("reader");
    let pass = tmp.path().join("pass");
    let bundle = tmp.path().join("bundle");
    fs::write(&pass, "temporary test").unwrap();
    let cli = |state: &Path, op: &str| {
        let mut cmd = Command::new(access::binary());
        cmd.arg(op).arg("--state").arg(state);
        cmd
    };
    let run = |cmd: &mut Command| {
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let start = |state: &Path| {
        Running(
            cli(state, "up")
                .args(["--no-tun", "--no-dns", "--no-vault"])
                .stdout(fs::File::create(state.with_extension("log")).unwrap())
                .spawn()
                .unwrap(),
        )
    };
    let addr = "/ip4/127.0.0.1/tcp/0";
    run(cli(&owner, "circle")
        .args([
            "init",
            "--name",
            "lab",
            "--device",
            "sender",
            "--listen",
            addr,
            "--passphrase-file",
        ])
        .arg(&pass));
    let host = start(&owner);
    let gate = until(|| {
        fs::read_to_string(owner.with_extension("log"))
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("Listening ").map(str::to_owned))
    });
    let did = run(&mut cli(&reader, "device"));
    run(cli(&owner, "circle")
        .args([
            "admit",
            "--name",
            "receiver",
            "--gate",
            &gate,
            "--passphrase-file",
        ])
        .arg(&pass)
        .arg("--out")
        .arg(&bundle)
        .arg(did));
    run(cli(&reader, "join").args(["--listen", addr]).arg(&bundle));
    let guest = start(&reader);
    adw::init().unwrap();
    let sender: Book = glib::MainContext::default()
        .block_on(request(
            &owner.with_extension("profile"),
            json!({"action":"create","name":"Morgan"}),
        ))
        .unwrap();
    let open = |state: &Path, book: Book| {
        let body = Box::new(Vertical, 0);
        let window = adw::Window::builder()
            .content(&body)
            .default_width(800)
            .default_height(690)
            .build();
        let root = state.with_extension("profile");
        let view = View {
            root: root.clone(),
            path: root,
            workspace: Some(state.to_owned()),
            session: IdentitySession::default(),
            choices: Rc::default(),
        };
        render(&body, &view, book);
        window.present();
        find(body.upcast_ref(), "Pair devices")
            .unwrap()
            .emit_clicked();
        let dialog = window.visible_dialog().unwrap();
        (window, dialog)
    };
    fn until<T>(mut get: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            glib::MainContext::default().iteration(false);
            if let Some(value) = get() {
                return value;
            }
            assert!(Instant::now() < end, "timeout waiting for pairing UI");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn click(dialog: &adw::Dialog, label: &str) {
        until(|| find(dialog.upcast_ref(), label).filter(|b| b.is_sensitive())).emit_clicked();
    }
    fn code(root: &gtk::Widget) -> Option<String> {
        if let Some(l) = root.downcast_ref::<gtk::Label>()
            && l.has_css_class("title-1")
        {
            return Some(l.text().into());
        }
        let mut child = root.first_child();
        while let Some(w) = child {
            if let Some(s) = code(&w) {
                return Some(s);
            }
            child = w.next_sibling();
        }
        None
    }
    let (first, a) = open(&owner, sender);
    click(&a, "Start pairing");
    until(|| find(a.upcast_ref(), "Close invitation"));
    let (second, b) = open(&reader, Book::default());
    for _ in 0..8 {
        click(&b, "Refresh");
        until(|| find(b.upcast_ref(), "Refresh").filter(|b| b.is_sensitive()));
        if find(b.upcast_ref(), "Request copy").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    click(&b, "Request copy");
    let token = until(|| code(b.upcast_ref()));
    click(&a, "Refresh");
    until(|| find(a.upcast_ref(), "Approve copy"));
    assert!(fill(a.upcast_ref(), "Code from the other device", &token));
    click(&a, "Approve copy");
    until(|| find(a.upcast_ref(), "Start pairing"));
    click(&b, "Finish pairing");
    until(|| find(b.upcast_ref(), "Copy card"));
    drop(guest);
    drop(host);
    click(&b, "Close copy");
    click(&b, "Open");
    until(|| find(b.upcast_ref(), "Copy ID"));
    first.close();
    second.close();
}
