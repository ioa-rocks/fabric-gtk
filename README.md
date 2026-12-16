# Fabric Desktop

One Rust application provides a GTK 4 window and a panel menu for a running
Rust Fabric node. It uses libadwaita and exports a StatusNotifierItem and
D-Bus menu. GNOME needs an AppIndicator host to display the menu. Without
one, the window opens normally. No Fabric Shell extension is required.

![Fabric overview on a disposable two-node network](docs/overview.png)

## Try it

Keep `fabric-gtk` and [`fabric-rs`](https://github.com/ioa-rocks/fabric-rs)
as sibling checkouts. Cargo uses the local client crate from the node.
Build with Rust
1.93 or newer, pkg-config, GTK 4.14+ and libadwaita 1.5+ development files.
On Ubuntu the development packages are `libgtk-4-dev` and `libadwaita-1-dev`.

```sh
git clone https://github.com/ioa-rocks/fabric-rs.git
git clone https://github.com/ioa-rocks/fabric-gtk.git
cd fabric-gtk
cargo build --manifest-path ../fabric-rs/Cargo.toml --locked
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
./target/debug/fabric-gtk --state "$workspace"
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

This first version monitors one circle at a time. Use the CLI to administer
the node, sign changes or edit bucket subscriptions. The UI opens no keys
and requires no additional service, browser or HTTP listener.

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
python3 tests/indicator.py
```

The last test needs both debug binaries, Python GObject bindings, a D-Bus
session launcher, Xvfb, xauth, xdotool and xclip. It starts a private session
and display, registers a test watcher and activates the real menu over D-Bus.
It checks paused display, manual refresh, clipboard contents and recovery
after temporarily hiding the demo Astral socket. Set `FABRIC_PREVIEW` to an
absolute output prefix to capture the overview, bucket details, diagnostics
and Astral pages with ImageMagick. This test does not exercise GNOME
Shell rendering or Wayland focus policy.
