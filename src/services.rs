//! The panel never runs commands supplied by a reporter. Only the local
//! Gallery CLI accepts actions. The optional fleet adapter is read-only.
use crate::monitor::{Event, Reply};
use async_channel::Sender;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

#[derive(Deserialize, PartialEq)]
pub struct Worker {
    pub bucket: String,
    pub state: String,
    pub deferred: Option<u64>,
}
#[derive(Deserialize)]
struct Listing {
    version: u32,
    workers: Vec<Worker>,
}

#[derive(Deserialize)]
pub struct Unit {
    pub running: u32,
    pub inactive: u32,
    pub failed: u32,
    pub missing: u32,
    pub unknown: u32,
    pub other: u32,
}
#[derive(Deserialize)]
pub struct Pool {
    pub free: u32,
    pub limit: u32,
}
#[derive(Deserialize)]
pub struct Service {
    pub runtime: String,
    pub running: u32,
    pub busy: u32,
    pub ready: u32,
    pub failed: u32,
    pub state: String,
}
#[derive(Deserialize)]
pub struct Runner {
    pub pool: Pool,
    pub services: BTreeMap<String, Service>,
}
#[derive(Deserialize)]
pub struct Reporter {
    pub node: String,
    pub device: String,
    pub status: String,
    last_contact_s: Option<f64>,
    pub runners: Option<BTreeMap<String, Option<Runner>>>,
    pub units: Option<BTreeMap<String, Unit>>,
}

impl Reporter {
    fn withdraw(&mut self, status: &str) {
        self.status = status.into();
        self.runners = None;
        self.units = None;
    }
    fn sanitize(&mut self) {
        if self.status != "live" {
            self.units = None;
            self.runners = None;
        } else if !self
            .last_contact_s
            .is_some_and(|age| (0.0..=10.0).contains(&age))
        {
            self.withdraw("stale");
        }
    }
}

pub enum Update {
    Tick,
    Refresh,
    Watch(bool),
    Local(Reply<Vec<Worker>>),
    Fleet(Reply<Vec<Reporter>>),
    Change(String, bool),
    Changed(Reply<()>),
}

#[derive(Default)]
pub struct Services {
    pub local: Option<Reply<Vec<Worker>>>,
    pub fleet: Option<Reply<Vec<Reporter>>>,
    pub watching: bool,
    pub changing: bool,
    checking: bool,
    probing: bool,
    local_at: Option<Instant>,
    scan_at: Option<Instant>,
    received: Option<Instant>,
}

fn valid(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn run(command: &mut Command, unavailable: &str) -> Reply<Vec<u8>> {
    let result = command.output().map_err(|_| unavailable.to_owned())?;
    if !result.status.success() || result.stdout.len() > 2 << 20 {
        return Err(if result.status.code() == Some(124) {
            "Request timed out".into()
        } else {
            unavailable.into()
        });
    }
    Ok(result.stdout)
}

fn gallery(workspace: &Path) -> Command {
    let bin = std::env::var_os("FABRIC_GALLERY_BIN")
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|path| path.with_file_name("ioa-gallery"))
                .filter(|path| path.is_file())
                .map(|p| p.into_os_string())
        })
        .unwrap_or_else(|| "ioa-gallery".into());
    let mut cmd = Command::new("/usr/bin/timeout");
    cmd.args(["-k", "2", "--", "18"])
        .arg(bin)
        .arg("services")
        .env("GALLERY_FABRIC_STATE", workspace);
    cmd
}

fn listing(workspace: &Path) -> Reply<Vec<Worker>> {
    let bytes = run(
        gallery(workspace).arg("list"),
        "Check Gallery on PATH and the systemd user session",
    )?;
    let data: Listing = serde_json::from_slice(&bytes).map_err(|_| "Invalid Gallery status")?;
    if data.version != 1 || !data.workers.iter().all(|w| valid(&w.bucket)) {
        return Err("Unsupported Gallery status".into());
    }
    Ok(data.workers)
}

fn change(workspace: &Path, id: &str, start: bool) -> Reply<()> {
    if !valid(id) {
        return Err("Invalid local bucket".into());
    }
    let mut cmd = gallery(workspace);
    if start {
        cmd.args(["start", id, "--enable"]);
    } else {
        cmd.args(["stop", id]);
    }
    run(
        &mut cmd,
        "Check Vault change feed support, bucket access and the systemd user session.",
    )
    .map(|_| ())
}

fn scan(workspace: &Path) -> Reply<Vec<Reporter>> {
    let bytes = run(
        Command::new("/usr/bin/timeout")
            .args([
                "-k",
                "2",
                "15",
                "python3",
                "-P",
                "-m",
                "aethera_examples.fleet",
                "show",
                "--json",
                "--state",
            ])
            .arg(workspace.join("store/astral")),
        "Check Astral and the optional fabric-py fleet reader",
    )?;
    let mut rows: Vec<Reporter> =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid fleet report")?;
    for row in &mut rows {
        row.sanitize();
    }
    Ok(rows)
}

fn spawn(tx: &Sender<Event>, work: impl FnOnce() -> Update + Send + 'static) {
    let tx = tx.clone();
    std::thread::spawn(move || {
        let _ = tx.send_blocking(Event::Services(work()));
    });
}

impl Services {
    /// Called on the UI thread. Single-flight requests stay independent of
    /// normal socket polls. Withhold old capacity even during a slow scan.
    pub fn update(
        &mut self,
        msg: Update,
        visible: bool,
        workspace: &Path,
        tx: &Sender<Event>,
    ) -> bool {
        let mut redraw = true;
        match msg {
            Update::Tick => redraw = false,
            Update::Refresh => {
                self.local_at = None;
                self.scan_at = None;
                redraw = false;
            }
            Update::Watch(on) => {
                self.watching = on;
                self.fleet = None;
                self.scan_at = None;
                self.received = None;
            }
            Update::Local(result) => {
                self.checking = false;
                self.local_at = Some(Instant::now());
                redraw = self.local.as_ref() != Some(&result);
                self.local = Some(result);
            }
            Update::Fleet(result) => {
                self.probing = false;
                if self.watching {
                    self.received = Some(Instant::now());
                    self.fleet = Some(result);
                }
            }
            Update::Change(id, start) => {
                if self.changing {
                    return false;
                }
                self.changing = true;
                let state = workspace.to_owned();
                spawn(tx, move || Update::Changed(change(&state, &id, start)));
            }
            Update::Changed(_) => {
                self.changing = false;
                self.local_at = None;
                self.local = None;
            }
        }
        if !visible {
            return false;
        }
        if !self.checking
            && !self.changing
            && self
                .local_at
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(4))
        {
            self.checking = true;
            let state = workspace.to_owned();
            spawn(tx, move || Update::Local(listing(&state)));
        }
        if self.watching {
            if let (Some(at), Some(Ok(rows))) = (self.received, &mut self.fleet) {
                for row in rows {
                    if row.status == "live"
                        && row.last_contact_s.unwrap_or(10.) + at.elapsed().as_secs_f64() > 10.
                    {
                        row.withdraw("stale");
                        redraw = true;
                    }
                }
            }
            if !self.probing
                && self
                    .scan_at
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(6))
            {
                self.probing = true;
                self.scan_at = Some(Instant::now());
                let state = workspace.to_owned();
                spawn(tx, move || Update::Fleet(scan(&state)));
            }
        }
        redraw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_and_failed_reporters_have_no_capacity() {
        for (status, age) in [
            ("live", 11),
            ("unreachable", 0),
            ("invalid", 0),
            ("live", 2),
        ] {
            let mut row: Reporter = serde_json::from_value(serde_json::json!({
                "node":"device","device":"did:key:test","status":status,"last_contact_s":age,
                "runners":{"processes":{"pool":{"free":3,"limit":4},"services":{}}},"units":{}
            }))
            .unwrap();
            row.sanitize();
            assert_eq!(row.runners.is_some(), status == "live" && age <= 10);
            assert_eq!(row.units.is_some(), row.runners.is_some());
        }
    }
    #[test]
    fn controls_only_accept_full_source_ids() {
        assert!(valid(&"b".repeat(64)));
        for id in ["--help", "Photos", "*", "abc", "", &"x".repeat(64)] {
            assert!(!valid(id))
        }
    }
}
