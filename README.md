# Fabric Desktop

One Rust application provides a GTK 4 window and a panel menu for a running
Rust Fabric node. It uses libadwaita and exports a StatusNotifierItem and
D-Bus menu. GNOME needs an AppIndicator host to display the menu. Without
one, the window opens normally. No Fabric Shell extension is required.

![Fabric overview on a disposable two-node network](docs/overview.png)

## Install on Linux

Fabric Desktop monitors a running [Rust Fabric node](https://github.com/ioa-rocks/fabric-rs).
If you already use `fabric-rs`, install the desktop as the same user.
For a new node, follow the [circle setup](https://github.com/ioa-rocks/fabric-rs/blob/main/docs/circles.md)
and start it with `fabric-rs up --state "$workspace"`. To try the UI without joining a real
circle, [run the demo](#try-the-demo).

### Install with APT

On Ubuntu 24.04 or 26.04 amd64, follow the [signed canary setup](https://apt.ioa.rocks/dists/install.html)
once. If you already use that canary, skip the node setup. Its original
APT preferences allow only `fabric-rs`. Add the desktop package on this
machine with the commands below. Keep dedicated gate channels unchanged.

```sh
sudo tee /etc/apt/preferences.d/fabric-gtk.pref >/dev/null <<'PREF'
Package: fabric-gtk
Pin: origin "apt.ioa.rocks"
Pin-Priority: 500
PREF
sudo apt update
sudo apt install fabric-gtk
/usr/bin/fabric-gtk --version
```

Open **Fabric Desktop** from Applications or use
`/usr/bin/fabric-gtk --state /path/to/workspace`. The package suggests
`fabric-rs` so a manually installed node can keep running. Installation
leaves your services, keys and login settings alone. A per-user launcher
takes precedence over the packaged one. If switching from `./install.sh`,
disable login startup, quit and run `./install.sh --uninstall` first.

Update with `sudo apt update && sudo apt install --only-upgrade fabric-gtk`.
Quit and relaunch the app after updating. To uninstall, turn off **Start at
login**, quit and run `sudo apt remove fabric-gtk`. Remove
`/etc/apt/preferences.d/fabric-gtk.pref` if you want to restore the
node-only package selection.

### Build from source

Use Rust and Cargo 1.93 or newer, Git, a C toolchain, pkg-config,
`glib-compile-resources`, GTK 4.14+
and libadwaita 1.5+ development files. On Ubuntu 24.04 and 26.04, install
the system dependencies with these commands.

```sh
sudo apt update
sudo apt install git build-essential pkg-config libglib2.0-dev-bin libgtk-4-dev libadwaita-1-dev
```

Check `rustc --version` and `cargo --version`. If either is missing or too
old, install [stable Rust](https://www.rust-lang.org/tools/install).
Cargo fetches a pinned copy of the Fabric client library on the first build.
Only the desktop checkout is required.

### Install from source for your user

```sh
git clone https://github.com/ioa-rocks/fabric-gtk.git
cd fabric-gtk
./install.sh
```

Run the installer without sudo. It builds a release binary, installs it
at `~/.local/bin/fabric-gtk` and adds **Fabric Desktop** to Applications
with a launcher and icon under `$XDG_DATA_HOME` (default `~/.local/share`).
Open it from Applications or run `~/.local/bin/fabric-gtk`. No node,
service, circle or login settings are changed.

**Update** from the same checkout with `git pull --ff-only && ./install.sh`.
Quit the old window with **Ctrl+Q** and relaunch to use the new build.

**Uninstall** by turning off **Preferences → Start at login** if enabled,
quitting the app and running `./install.sh --uninstall` in the checkout.
The installer checks its saved hashes before updating or removing files
and stops if it finds an unrelated or edited installation.

### Manual binary install

For the Fabric icon in GNOME Applications and Alt-Tab, use the per-user
installer or the Debian package. GNOME matches windows to the installed
`rocks.ioa.Fabric.desktop` launcher.

For a command-line launch without a menu entry, use the same prerequisites
and run these commands from a fresh `fabric-gtk` checkout instead of
`./install.sh`. Choose one installation method per location.

```sh
cargo build --locked --release
install -Dm755 target/release/fabric-gtk "$HOME/.local/bin/fabric-gtk"
"$HOME/.local/bin/fabric-gtk" --version
```

To remove a manual install, disable login startup, quit and remove
`~/.local/bin/fabric-gtk`.

### Build a Debian package

With the source prerequisites above, install `dpkg-dev`, `binutils`
and `desktop-file-utils`. In a clean Git checkout, choose an unused
Debian version and run

```sh
scripts/apt/build.sh 0.1.0-1
deb=target/deb/fabric-gtk_0.1.0-1_$(dpkg --print-architecture).deb
dpkg-deb --info "$deb"
```

The script builds for the host architecture, records the source revision
in `--version` and derives runtime dependencies from the executable.
Build on the oldest supported system or verify the package on that
system before publishing. Building installs nothing.

## Try the demo

From the desktop checkout, use Python 3 and an installed `fabric-rs` on
your PATH. If you need a demo node binary, build it next to the desktop
checkout with `git clone https://github.com/ioa-rocks/fabric-rs.git ../fabric-rs`
and `cargo build --manifest-path ../fabric-rs/Cargo.toml --locked`.

```sh
cargo build --locked
./demo.py
```

The Python 3 demo starts two temporary Rust nodes on loopback with TUN off.
It adds a third offline device, three buckets, a Documents folder, a
second Photography replica, an Astral queue and two boards. Open
**Diagnostics** and run the example command printed by the demo in a
second terminal. Press **Ctrl+R** to see the post count change. Choose **Quit Fabric Desktop** or press **Ctrl+Q** to stop
the demo and remove its temporary workspace. The demo uses a separate
application ID and disables login startup. Keep any files you want to
save outside the demo folder.

The demo prefers the sibling debug build and falls back to `fabric-rs`
on your PATH. Set `FABRIC_BIN=/usr/bin/fabric-rs` to select an installed
node explicitly. With the `0.1.0-3` canary the demo uses shared queues
in place of boards. Watch pending events change in Diagnostics.

## Monitor a real node

```sh
# Use /usr/bin/fabric-gtk for APT or ~/.local/bin/fabric-gtk for a user build
bin=/usr/bin/fabric-gtk
"$bin"
# For a different workspace, quit the first instance and supply its directory
"$bin" --state /path/to/workspace
```

Use the same workspace and Unix user as `fabric-rs up`. The app also reads
`FABRIC_STATE` and otherwise looks in `$XDG_DATA_HOME/fabric-rs`, normally
`~/.local/share/fabric-rs`. To inspect a secondary circle, pass its workspace
under `$workspace/circles/<label>`. The running instance keeps the first
workspace until you quit. Starting it again presents its window.

- Click the panel icon for the first eight buckets, **All buckets** and
  **Open Fabric**. Selecting a bucket opens its details. **Open Folder**
  launches a configured working directory or mount in the file manager.
- The dot is green with peers connected, gray with none, blue during a
  download, amber when something needs attention and red when the Fabric
  control socket is unavailable. Local file counts are separate from
  download activity. A fetch shorter than the polling interval may not appear.
- **Ctrl+W** hides the window when a panel host is present. Without a host,
  closing quits the app. **Ctrl+Q** always quits. Neither stops your node.
- **Start at login** is opt-in. It writes a per-user XDG autostart entry
  for the current binary and workspace with `--background`. Keep the
  binary at that location. It opens the window if no panel host is available.

The desktop monitors one circle at a time. Use the CLI for node
administration and bucket subscriptions. [Identities](#identities) can
request individual grant changes through the local Fabric CLI.

## Services

Choose **Services** from the panel menu or sidebar, or press **Ctrl+J**.
The first section shows this node's Fabric, Vault and Astral checks.
**Ctrl+R** requests fresh observations. Leave the page or hide the window
to suspend optional polling. The ordinary tray monitor keeps running.

### Watch other devices

**Watch fleet** asks advertised Astral reporters for service counts and
worker availability every six seconds while the page is visible. This is
opt-in because each probe creates ordinary queue traffic. Use it in a
trusted test circle. It requires Python 3.11 or newer and the experimental
`aethera_examples.fleet` module from fabric-py on the Python search path.
For a source checkout, launch the app with
`PYTHONPATH=/path/to/fabric-py/src fabric-gtk`. Quit an existing instance
first. Check the adapter independently with the same environment.

```sh
python3 -P -m aethera_examples.fleet show --json --state "$workspace/store/astral"
```

Each participating device must run its own configured reporter. The
reader checks each reply signer against the advertised device key.
Names are self-selected. Hover over a reporter for its full identity.
Nodes without a reporter are outside this inventory. A missing service,
a dormant worker and an unreachable reporter have different meanings.
Counts expire after ten seconds and describe a sample. They make no
reservation and say nothing about successful application requests.
Remote rows offer no commands.

### Start a local Gallery worker

Use a change-aware Vault daemon and a Gallery binary with `services`
support. The desktop looks for `ioa-gallery` beside its own executable,
then on PATH. Set `FABRIC_GALLERY_BIN` to an absolute binary path to
override that choice. The selected Fabric workspace and Gallery profile
determine which workers appear. Set `GALLERY_PROFILE` to select a
non-default profile.

Select **Start** beside a source bucket. Check the full ID and confirm
local storage of **unencrypted precise locations and previews**. The
worker runs as a transient systemd user service and only processes
originals already available here. It cannot publish a snapshot. Vault's
own placement policy still applies. A deferred count means some inputs
need another pass. **Stop** ends the managed worker and retains the
index. Closing the desktop leaves workers running. The page polls the
user manager every four seconds. Workers launched manually in a terminal
are outside these controls.

## Diagnostics

Choose **Diagnostics** from the panel menu or press **Ctrl+D** in the
window. Each card shows when the local API last answered or failed and
how long the query took. **Ready** means the API responded. Check the
counts and the service page for work that still needs attention.

![Service checks and recent changes on the demo network](docs/diagnostics.png)

- **Ctrl+R** checks all three services. Click a card to inspect that service.
- **Recent changes** keeps the latest 100 observed changes in memory for
  this session. Filter by service or pause the display while the menu and
  collector keep running. Resume to catch up. Short events between polls
  may be missed. Times are local observation times.
- **Copy summary** copies the displayed check times, response times,
  service states and counts. It omits names, IDs, paths, error text and
  history. The on-screen view can show private names and errors.
- **Devices** shows the active TUN interface and DNS suffix when reported.
  [Bucket details](docs/replicas.png) shows local participation, storage,
  cache limits and timestamped peer reports. An online peer can have an
  old report. Check the file separately before relying on a second copy.
- [Astral](docs/astral.png) separates local boards from queues. It shows
  local post counts, queued and failed sends, and known remote hosts with
  pinning and connection state. A route alone cannot tell us what a remote
  journal contains. The panel never reads posts or advances a cursor.

## Development

`src/monitor.rs` polls the three Unix sockets on a Tokio worker via the
[`fabric-client` crate](https://github.com/ioa-rocks/fabric-rs/tree/main/crates/fabric-client).
Fabric, Vault and Astral refresh independently
every 3, 15 and 8 seconds respectively. Opening the menu or pressing
refresh requests fresh data. `src/indicator.rs` exports the menu.
`src/panel.rs` receives events on GTK's main thread and coordinates
navigation. Page construction lives under `src/views/`.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
./tests/install.sh
cargo build --locked
python3 tests/indicator.py
```

The installer test uses a temporary home and needs `desktop-file-validate`
from `desktop-file-utils`. The indicator test needs the desktop debug
binary, a Rust node, Python GObject bindings, a D-Bus session launcher,
Xvfb, xauth, xprop, xdotool and xclip. It starts a private session
and display, registers a test watcher and activates the real menu over D-Bus.
It checks paused display, manual refresh, clipboard contents and recovery
after temporarily hiding the demo Astral socket. Set `FABRIC_PREVIEW` to an
absolute output prefix to capture the overview, bucket details, diagnostics
and Astral pages with ImageMagick. This test does not exercise GNOME
Shell rendering or Wayland focus policy.

## Identities

Open **Identities** from the sidebar or panel menu with **Ctrl+P**.
Use a matching Fabric CLI with [identity support](https://github.com/ioa-rocks/fabric-rs/tree/5fd2c81f0dc4759d814353fc4eb1b9e598f525d7/crates/ioa-identity).
The desktop first checks an absolute `FABRIC_BIN`, then a sibling
executable, then PATH. Use a trusted build. Older packages can still
monitor the node, but lack the required identity and inventory commands.

### Try disposable identities

With the two source checkouts side by side, build and launch the demo.

```sh
cargo build --locked --manifest-path ../fabric-rs/Cargo.toml
cargo build --locked
./demo.py
```

Open **Identities** and inspect the Research assistant and Index worker.
Revoke the assistant's grant and check **Astral → subject:project → Access**.
The index worker keeps its separate queue permissions. Ctrl+Q closes the
temporary workspace. The demo uses device-issued credentials and a random
circle passphrase. Use your own test circle for owner-signed grants.

### Multiple local identities

Open **Identities** with **Ctrl+P**. Create your first local account or
use your existing one. Under **My identities**, choose **New identity**,
enter a display name and click **Create local account**. The new identity
starts with an empty contact book. **Switch** changes the selected card
and contact book. The selection survives navigation and refresh. Quitting
and relaunching Desktop returns to the original profile.

Each identity has its own keys and signed contact book. Display names can
repeat. Check the ID before copying a card or changing contacts. Switching
leaves the device, circle and **Local grants** unchanged. Other applications
keep their own selections.

To try it with two test identities, copy the first public card and keep
its full ID separately. Switch to the second identity and open **Add
contact**. Enter a local name, paste the card and confirm the ID. Switch
back to see the first book unchanged. When exchanging cards with someone
else, compare **Copy ID** over a separate trusted channel. Optional local
categories include people, agents, services, devices and organizations.

**Use test accounts only.** Keys and contacts are plaintext files without
recovery or device sync. The original profile stays in `ioa-people` under
the user data directory (or `IOA_PEOPLE_PROFILE`). Additional profiles
live in private `profile-<uuid>` subdirectories. Keep the entire directory
private. Anyone with access can associate the identities. A custom
`IOA_PEOPLE_HELPER` keeps the single-profile interface for legacy helpers
and the hosting lab.

### Pair devices

Pairing gives another device a **read-only copy**. It can display
the public card and optionally a snapshot of your contacts. The other
device cannot sign for you or change the original. Use test identities.

Use a current Fabric Desktop and a matching `fabric-rs` with
`fabric-rs pair --help` on both devices. Run Fabric on both in the
same trusted circle with Astral enabled. The receiver needs an unlocked
desktop keyring implementing Secret Service. On Ubuntu install the helper
with `sudo apt install libsecret-tools` if `secret-tool` is missing.

1. On the original device, press **Ctrl+P**, select a local identity,
   open **Pair devices** and click **Start pairing**.
2. On the receiver, open **Ctrl+P → Pair devices**. An empty profile
   works. Click **Refresh** if needed. Match the device and invitation
   label, then click **Request copy**.
3. On the original, click **Refresh**. Check the requesting device and
   type the 12 characters shown on the receiver. Read them directly
   from your own device. The code identifies this request and is public.
   Leave contacts unchecked to share just the card. Including contacts
   sends every local alias, ID, category and verification time.
4. Choose **Approve copy**. On the receiver, click **Finish pairing**
   within ten minutes. Compare the full account IDs on the two devices.

Reopen the copy offline under **Pair devices → Read-only copies**.
The device key lives in the receiving keyring. Other processes under
the same user may have access. Existing account keys remain in their
original plaintext files. The copy does not receive future changes.
**Remove link** on the owner removes the saved recipient. **Forget** on
the receiver removes that copy and its key. Neither can recall exported
data. See [Fabric pairing](https://github.com/ioa-rocks/fabric-rs/tree/main/crates/ioa-identity#pair-a-second-device)
for invitation metadata and limits.

### Accounts and access

**Local grants** groups the inventory by audience DID. It includes
agents that have no contact card. Categories and names are descriptive.
Confirm the recipient's signing DID independently. A verified contact
does not automatically control a grant. Forgetting a contact keeps
existing permissions intact. The inventory covers grants issued in the
selected workspace. It cannot establish all effective access.

- **Issue grant** takes a DID, one exact resource, a verb and a new
  absolute proof path. **Grant** on an existing key pins that recipient.
  The desktop currently issues one-day grants. Send the saved public
  proof to the holder separately.
- **Access** in a Vault bucket or hosted Astral subject pins the resource
  and includes matching wildcard grants and board publisher managers.
  A blob grant covers the bucket by known digest and requires a host with
  guest transfers enabled. It does not list files.
- **Revoke** withdraws the entire selected grant, including other scopes
  on that grant and delegated descendants. Other grants stay independent.
  Allow time for propagation. Use Ctrl+R to reload local state.

For owner operations the desktop passes the entered passphrase to the
local Fabric process through a pipe. Device-issued withdrawals use the
local device key. Neither operation sends the passphrase to a remote node.
