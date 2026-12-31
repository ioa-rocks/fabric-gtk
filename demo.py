#!/usr/bin/env python3
"""Run two loopback nodes with disposable state until Fabric Desktop quits."""
import json
import os
import secrets
import shlex
import shutil
import subprocess
import tempfile
import time
from contextlib import contextmanager, ExitStack
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEV_NODE = HERE.parent / "fabric-rs/target/debug/fabric-rs"
NODE = Path(os.getenv("FABRIC_BIN") or
            (DEV_NODE if DEV_NODE.is_file() else shutil.which("fabric-rs") or DEV_NODE))
APP = HERE / "target/debug/fabric-gtk"
LISTEN = "/ip4/127.0.0.1/tcp/0"


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def cli(*args, content=None):
    return subprocess.run([NODE, *args], input=content, text=True, check=True,
                          stdout=subprocess.PIPE, timeout=15).stdout.strip()


def supports_boards():
    # The first packaged canary supports queues only.
    return "board" in cli("astral", "subject", "--help").split("possible values:")[-1]


def start(stack, workspace):
    log = workspace.with_suffix(".log")
    with log.open("w") as out:
        node = subprocess.Popen([NODE, "up", "--state", workspace, "--no-tun"],
                                stdout=out, stderr=out)
    stack.callback(stop, node)
    for _ in range(100):
        if node.poll() is not None:
            break
        for line in log.read_text().splitlines():
            if line.startswith("Listening ") and (workspace / "store/control.sock").is_socket():
                return line.split()[1]
        time.sleep(0.05)
    raise RuntimeError(log.read_text())


@contextmanager
def lab():
    if not (APP.exists() and NODE.exists()):
        raise SystemExit("Build fabric-rs and fabric-gtk first. See README.md.")
    with tempfile.TemporaryDirectory(prefix="fabric-demo-") as directory, ExitStack() as stack:
        root = Path(directory)
        desk = root / "desk"
        secret = root / "pass"
        secret.touch(mode=0o600)
        secret.write_text(secrets.token_hex(24))
        owner = ["--state", desk, "--passphrase-file", secret]
        cli("circle", "init", *owner, "--name", "personal", "--device", "studio-desk",
            "--listen", LISTEN)
        pin = start(stack, desk)
        for name in ["laptop", "studio-server"]:
            device = cli("device", "--state", root / name)
            bundle = root / (name + ".json")
            cli("circle", "admit", device, *owner, "--name", name, "--gate", pin, "--out", bundle)
            cli("join", "--state", root / name, "--listen", LISTEN, bundle)
        start(stack, root / "laptop")
        for name, count in [("Documents", 5), ("Photography", 2), ("Projects", 3)]:
            cli("bucket", *owner, "create", name)
            for n in range(count):
                cli("bucket", "--state", desk, "put", name, "-", "--name", f"notes-{n}.txt",
                    content=f"Sample file {n} in {name}")
        cli("bucket", "--state", desk, "place", "Documents", "folder", root / "Documents")
        laptop = root / "laptop"
        for _ in range(100):
            catalog = json.loads(cli("bucket", "--state", laptop, "list"))
            if any(b["name"] == "Photography" for b in catalog):
                break
            time.sleep(0.1)
        cli("bucket", "--state", laptop, "place", "Photography", "full")
        cli("astral", "--state", desk, "subject", "subject:queues/jobs", "--delivery", "shared")
        delivery = "board" if supports_boards() else "shared"
        cli("astral", "--state", desk, "subject", "subject:project", "--delivery", delivery)
        cli("astral", "--state", desk, "append", "subject:project", "First draft", "--kind", "message")
        cli("astral", "--state", root / "laptop", "subject", "subject:review", "--delivery", delivery)
        cli("astral", "--state", desk, "host", "subject:review", "laptop")
        # Older binaries lack typed grants and the built-in identity command.
        identities = "--identity-kind" in cli("circle", "grant", "new", "--help")
        if identities:
            for kind, name, subject, verbs in [
                    ("agent", "Research assistant", "subject:project", "read"),
                    ("service", "Index worker", "subject:queues/jobs", "claim,ack")]:
                cli("circle", "--state", desk, "grant", "new", "--device", "--res", subject,
                    "--verbs", verbs, "--identity-kind", kind, "--label", name,
                    "--out", root / f"{kind}.key")
        # Both profile controls must stay inside this disposable workspace.
        env = dict(os.environ, XDG_CONFIG_HOME=str(root / "config"), FABRIC_DEMO="1",
                   GALLERY_PROFILE=str(root / "gallery"), FABRIC_BIN=str(NODE.resolve()),
                   IOA_PEOPLE_PROFILE=str(root / "contacts"))
        env.pop("IOA_PEOPLE_HELPER", None)
        if identities:
            cli("identity", "--profile", root / "contacts",
                content=json.dumps({"action": "create", "name": "Alex"}))
        yield desk, env


if __name__ == "__main__":
    with lab() as (desk, env):
        print("To add an event while watching Diagnostics, run in another terminal:")
        print(shlex.join([str(NODE), "astral", "--state", str(desk), "append",
                          "subject:project", "Another draft", "--kind", "message"]))
        print("Choose Quit Fabric Desktop or Ctrl+Q to end the demo.", flush=True)
        subprocess.run([APP, "--state", desk], env=env, check=True)
