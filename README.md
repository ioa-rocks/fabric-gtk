# Fabric Desktop

One Rust application provides a GTK 4 window and a panel menu for a running
Rust Fabric node. It uses libadwaita and exports a StatusNotifierItem and
D-Bus menu. GNOME needs an AppIndicator host to display the menu. Without
one, the window opens normally. No Fabric Shell extension is required.

![Fabric overview on a disposable two-node network](docs/overview.png)

## Try it

Keep `fabric-gtk` and `fabric-rs` as sibling checkouts. Build with Rust
1.93 or newer, pkg-config, GTK 4.14+ and libadwaita 1.5+ development files.
On Ubuntu the development packages are `libgtk-4-dev` and `libadwaita-1-dev`.

```sh
cargo build --manifest-path ../fabric-rs/Cargo.toml --locked
cargo build --locked
./demo.py
```

The Python 3 demo starts two temporary Rust nodes on loopback with TUN off.
It adds a third offline device, three buckets, a Documents folder and an
Astral queue. Choose **Quit Fabric Desktop** or press **Ctrl+Q** to stop
the demo and remove its temporary workspace. The demo uses a separate
application ID and disables login startup. Keep any files you want to
save outside the demo folder.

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

## Development

`src/monitor.rs` polls the three Unix sockets on a Tokio worker via the
sibling `fabric-client` crate. Fabric, Vault and Astral refresh independently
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
session launcher, Xvfb, xauth and xdotool. It starts a private session
and display, registers a test watcher and activates the real menu over D-Bus.
Set `FABRIC_PREVIEW` to an absolute output prefix to capture the overview
and bucket details with ImageMagick. This test does not exercise GNOME
Shell rendering or Wayland focus policy.
