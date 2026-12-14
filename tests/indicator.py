"""Exercise the exported menu on a private bus and X display."""
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from gi.repository import Gio, GLib

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from demo import APP, lab, stop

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

    with lab() as (desk, env):
        # Start before the panel. The app should remain reachable and register
        # when the desktop catches up.
        cmd = [APP, "--state", desk, "--background"]
        app = subprocess.Popen(cmd, env=env)
        try:
            wait_until(visible)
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
            click("Photography  ·  2/2 local")
            window = wait_until(visible)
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
            Gio.bus_unown_name(watcher)
            wait_until(visible)
            services.clear()
            Gio.bus_own_name_on_connection(bus, WATCHER, Gio.BusNameOwnerFlags.NONE, None, None)
            wait_until(lambda: services)
            click("Quit Fabric Desktop")
            assert app.wait(timeout=5) == 0
            assert (desk / "store/control.sock").is_socket()
            print("Passed late host, hidden start, bucket click, hide, reopen, panel restart and quit")
        finally:
            stop(app)


if __name__ == "__main__":
    if sys.argv[1:] == ["--private"]:
        test()
    else:
        with tempfile.TemporaryDirectory() as temp:
            env = dict(os.environ, GDK_BACKEND="x11", GSK_RENDERER="cairo", GTK_A11Y="none",
                       G_DEBUG="fatal-criticals", XDG_RUNTIME_DIR=temp, XDG_CACHE_HOME=temp,
                       XDG_DATA_HOME=temp, XDG_CONFIG_HOME=temp)
            subprocess.run(["dbus-run-session", "--", "xvfb-run", "-a", "-s", "-screen 0 1280x960x24 -noreset", sys.executable,
                            __file__, "--private"], env=env, check=True, timeout=60)
