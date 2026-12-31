"""Exercise the exported menu on a private bus and X display."""
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from gi.repository import Gio, GLib

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from demo import APP, cli, lab, stop, supports_boards

WATCHER = "org.kde.StatusNotifierWatcher"
XML = """
<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
  </interface>
</node>"""


def wait_until(check):
    for _ in range(120):
        GLib.MainContext.default().iteration(False)
        if result := check():
            return result
        time.sleep(0.05)
    raise AssertionError(f"Timed out waiting for {check}")


def visible():
    search = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "^Fabric$"],
                            capture_output=True, text=True)
    if search.returncode not in (0, 1):
        raise RuntimeError(search.stderr)
    return search.stdout.strip()


def test():
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    services = []
    def register(conn, sender, path, iface, method, args, invocation):
        services.append(args.unpack()[0])
        invocation.return_value(None)

    info = Gio.DBusNodeInfo.new_for_xml(XML)
    bus.register_object("/StatusNotifierWatcher", info.interfaces[0], register,
                        lambda *_: GLib.Variant("b", True), None)

    def menu(method, args):
        return bus.call_sync(services[0], "/MenuBar", "com.canonical.dbusmenu",
                             method, args, None, Gio.DBusCallFlags.NONE, 3000).unpack()

    def layout():
        _, (_, _, items) = menu("GetLayout", GLib.Variant("(iias)", (0, -1, ["label"])))
        return {props["label"]: i for i, props, _ in items if "label" in props}

    def click(label):
        item = layout()[label]
        menu("Event", GLib.Variant("(isvu)", (item, "clicked", GLib.Variant("i", 0), 0)))

    def press(x, y):
        subprocess.run(["xdotool", "mousemove", "--window", window, str(x), str(y), "click", "1"],
                       check=True)

    def copy_summary():
        press(866, 95)
        return subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                       text=True, timeout=3)

    def refresh():
        subprocess.run(["xdotool", "windowfocus", window, "key", "--clearmodifiers", "ctrl+r"],
                       check=True)

    with lab() as (desk, env):
        boards = supports_boards()
        # Start before the panel. The app should remain reachable and register
        # when the desktop catches up.
        cmd = [APP, "--state", desk, "--background"]
        app = subprocess.Popen(cmd, env=env)
        try:
            window = wait_until(visible)
            # The demo runs without an installed icon or launcher.
            props = subprocess.check_output(
                ["xprop", "-id", window, "WM_CLASS", "_NET_WM_ICON"], text=True)
            assert 'WM_CLASS(STRING) = "fabric-gtk", "fabric-gtk"' in props, props[:200]
            assert "_NET_WM_ICON(CARDINAL)" in props, props[:200]
            watcher = Gio.bus_own_name_on_connection(bus, WATCHER, Gio.BusNameOwnerFlags.NONE, None, None)
            wait_until(lambda: services)
            click("Quit Fabric Desktop")
            assert app.wait(timeout=5) == 0
        finally:
            stop(app)
        services.clear()
        app = subprocess.Popen(cmd, env=env)
        try:
            wait_until(lambda: services)
            wait_until(lambda: "All buckets (3)" in layout())
            wait_until(lambda: "studio-desk  ·  Connected" in layout())
            assert not visible()
            print(list(layout()))
            if os.getenv("FABRIC_PREVIEW"):
                def second_copy():
                    buckets = json.loads(cli("bucket", "--state", desk, "list"))
                    return any(peer["held"] == 2 for b in buckets if b["name"] == "Photography"
                               for peer in b["peers"])
                wait_until(second_copy)
            click("Photography  ·  2/2 local")
            window = wait_until(visible)
            refresh()
            time.sleep(0.4)
            if output := os.getenv("FABRIC_PREVIEW"):
                subprocess.run(["import", "-window", window, output + "-detail.png"], check=True, timeout=5)
            subprocess.run(["xdotool", "windowfocus", window, "key", "ctrl+w"], check=True)
            wait_until(lambda: not visible())
            click("Open Fabric")
            wait_until(visible)
            if output:
                time.sleep(0.4)
                subprocess.run(["import", "-window", visible(), output + ".png"], check=True, timeout=5)
            subprocess.run(["xdotool", "windowfocus", visible(), "key", "ctrl+w"], check=True)
            wait_until(lambda: not visible())
            click("Services")
            wait_until(visible)
            time.sleep(0.3)
            subprocess.run(["xdotool", "windowfocus", visible(), "key", "ctrl+w"], check=True)
            wait_until(lambda: not visible())
            click("Diagnostics")
            window = wait_until(visible)
            time.sleep(0.35)
            # Pause the display. The menu should keep receiving live data.
            press(906, 295)
            cli("astral", "--state", desk, "append", "subject:project", "Updated draft")
            cli("bucket", "--state", desk, "put", "Documents", "-", "--name", "draft.txt",
                content="Second revision")
            refresh()
            wait_until(lambda: "Documents  ·  6/6 local" in layout())
            frozen = copy_summary()
            assert "10 / 10 local" in frozen and ("1 post" if boards else "0 boards") in frozen, frozen
            press(906, 295)
            summary = copy_summary()
            print(summary)
            assert ("2 posts" if boards else "0 boards") in summary and "11 / 11 local" in summary
            assert not any(x in summary for x in ["studio-desk", "Documents", "subject:", "draft", str(desk)])
            if output:
                subprocess.run(["xdotool", "mousemove", "--window", window, "165", "450"], check=True)
                time.sleep(3)
                subprocess.run(["import", "-window", window, output + "-diagnostics.png"], check=True, timeout=5)
                press(770, 159)
                time.sleep(0.5)
                subprocess.run(["import", "-window", window, output + "-astral.png"], check=True, timeout=5)
                subprocess.run(["xdotool", "windowfocus", window, "key", "ctrl+d"], check=True)
                time.sleep(0.3)
            # Make just the disposable Astral API unavailable, then restore it.
            socket = desk / "store/astral/control.sock"
            hidden = socket.rename(socket.with_suffix(".hidden"))
            try:
                refresh()
                wait_until(lambda: "studio-desk  ·  Needs attention" in layout())
                assert "Astral  Unavailable" in copy_summary()
            finally:
                hidden.rename(socket)
            refresh()
            wait_until(lambda: "studio-desk  ·  Connected" in layout())
            assert "Astral  Ready" in copy_summary()
            subprocess.run(["xdotool", "windowfocus", window, "key", "ctrl+w"], check=True)
            wait_until(lambda: not visible())
            Gio.bus_unown_name(watcher)
            wait_until(visible)
            services.clear()
            Gio.bus_own_name_on_connection(bus, WATCHER, Gio.BusNameOwnerFlags.NONE, None, None)
            wait_until(lambda: services)
            click("Quit Fabric Desktop")
            assert app.wait(timeout=5) == 0
            assert (desk / "store/control.sock").is_socket()
            print("Passed late host, hidden start, bucket click, hide, reopen, diagnostics, pause, recovery, panel restart and quit")
        finally:
            stop(app)


if __name__ == "__main__":
    if sys.argv[1:] == ["--private"]:
        test()
    else:
        with tempfile.TemporaryDirectory() as temp:
            env = dict(os.environ, GDK_BACKEND="x11", GDK_SCALE="1", GDK_DPI_SCALE="1", GSK_RENDERER="cairo", GTK_A11Y="none",
                       G_DEBUG="fatal-criticals", XDG_RUNTIME_DIR=temp, XDG_CACHE_HOME=temp,
                       XDG_DATA_HOME=temp, XDG_CONFIG_HOME=temp)
            subprocess.run(["dbus-run-session", "--", "xvfb-run", "-a", "-s", "-screen 0 1280x960x24 -noreset", sys.executable,
                            __file__, "--private"], env=env, check=True, timeout=60)
