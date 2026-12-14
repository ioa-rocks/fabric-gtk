//! Only manage our own XDG login entry, on explicit user action.
use fabric_client::Client;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const HEADER: &str = "[Desktop Entry]\nX-Fabric-Managed=true\n";

pub fn path() -> PathBuf {
    gtk::glib::user_config_dir().join("autostart/rocks.ioa.Fabric.desktop")
}

// Desktop Entry values are unescaped once, then parsed as Exec arguments.
fn quote(path: &Path) -> io::Result<String> {
    let value = path
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Unsupported login path"))?;
    let mut escaped = String::new();
    for ch in value.chars() {
        if matches!(ch, '"' | '$' | '`' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    Ok(format!(
        "\"{}\"",
        escaped.replace('\\', r"\\").replace('%', "%%")
    ))
}

fn entry(client: &Client) -> io::Result<String> {
    let binary = quote(&std::env::current_exe()?)?;
    let args = format!("--state {}", quote(client.workspace())?);
    Ok(format!(
        "{HEADER}Type=Application\nName=Fabric\nExec={binary} --background {args}\n"
    ))
}

pub fn set(path: &Path, client: &Client, enabled: bool) -> io::Result<()> {
    if enabled {
        let text = entry(client)?;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::File::create_new(path)?.write_all(text.as_bytes())
    } else {
        if !fs::read_to_string(path)?.starts_with(HEADER) {
            return Err(io::Error::other("Login entry is managed externally"));
        }
        fs::remove_file(path)
    }
}

#[test]
fn login_opt_in_round_trip_and_external_entry_protection() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("fabric.desktop");
    let client = Client::new("/tmp/a quoted \"workspace\" $special %f");
    set(&path, &client, true).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.contains(r#"--background --state "/tmp/a quoted \\"workspace\\" \\$special %%f""#)
    );
    set(&path, &client, false).unwrap();
    assert!(!path.exists());
    fs::write(&path, "externally managed").unwrap();
    assert!(set(&path, &client, true).is_err());
    assert!(set(&path, &client, false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "externally managed");
}
