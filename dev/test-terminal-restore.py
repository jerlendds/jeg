"""Linux desktop smoke test. Run after dev/build.sh with a display available."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

bins = Path(__file__).resolve().parents[1] / "zed/target/debug"


def ja(*args):
    return subprocess.check_output([bins / "ja", *args], env=env, text=True, timeout=5).strip()


def relays(editor):
    addresses = []
    for thread in Path(f"/proc/{editor.pid}/task").glob("*/children"):
        try:
            children = thread.read_text().split()
        except FileNotFoundError:
            continue
        for pid in children:
            try:
                args = Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
            except FileNotFoundError:
                continue
            if args[1:2] == [b"attach"] and Path(os.fsdecode(args[0])).name == "ja":
                addresses.append(os.fsdecode(args[2]))
    return sorted(addresses)


def reopen(expected):
    editor = subprocess.Popen([bins / "zed", "--user-data-dir", profile, project], env=env)
    try:
        for _ in range(200):
            assert editor.poll() is None
            if relays(editor) == sorted(expected):
                time.sleep(1)
                break
            time.sleep(.1)
        assert relays(editor) == sorted(expected), (relays(editor), expected)
        assert {s["address"]: s["pid"] for s in json.loads(ja("ls"))
                if s["status"] == "Running"} == expected
    finally:
        editor.terminate()
        editor.wait(timeout=10)


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    profile, project = root / "profile", root / "project"
    profile.mkdir()
    project.mkdir()
    env = dict(os.environ, JEG_CORE_HOME=str(root / "core"), JEG_TERMINAL_SERVICE="1")
    env.pop("JEG_TERMINAL", None)
    daemon = subprocess.Popen([bins / "jegd"], env=env)
    try:
        for _ in range(100):
            if (root / "core/core.sock").exists():
                break
            time.sleep(.05)
        ja("run", "--keep", "--", "/bin/cat")
        ja("kill", ja("run", "--keep", "--", "/bin/cat"))
        for launch in range(2):
            if launch:
                ja("run", "--", "/bin/cat")
            reopen({s["address"]: s["pid"] for s in json.loads(ja("ls"))
                    if s["status"] == "Running"})
    finally:
        daemon.terminate()
        daemon.wait(timeout=5)
