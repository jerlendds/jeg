"""Run with python3 smoke.py /path/to/target/debug [--windows] after building cli, zed and jegd."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

bin_dir = Path(sys.argv[1]).resolve()


def invoke(*args, code=0):
    result = subprocess.run([bin_dir / "cli", *args], capture_output=True, text=True, timeout=35)
    assert result.returncode == code, (args, result.returncode, result.stdout, result.stderr)
    reply = json.loads(result.stdout)
    assert reply["ok"] == (code == 0), reply
    return reply.get("value", reply.get("error"))


def offline(root):
    profile = root / "untouched"
    mod = root / "probe"
    mod.mkdir()
    (mod / "mod.json").write_text(json.dumps({
        "name": "Probe", "permissions": ["terminal.links"],
        "links": [{"kind": "url", "pattern": "^https:"}],
    }))
    source = mod / "main.js"
    link = mod / "link.js"
    link.write_text('export function handleLink() { throw Error("must never run"); }')
    source.write_text('import {View,div} from "gpui-kit"; export default class extends View {render(){return div().child("test")}}')
    assert invoke("mod", "check", mod, "--profile", profile)["deferred"]
    link.write_text("export const handleLink = false;")
    assert "link.js" in invoke("mod", "check", mod, code=1)
    link.write_text('export function handleLink() {return "pass"}')
    source.write_text(source.read_text().replace('.child("test")', '.transition("opacity",0,3,200)'))
    invoke("mod", "check", mod, code=1)
    (mod / "mod.json").write_text('{"name":""}')
    assert "mod.json" in invoke("mod", "check", mod, code=1)
    (mod / "mod.json").write_text('{"name":"Probe","permissions":["diagnostics.read"]}')
    source.write_text('import {View} from "gpui-kit"; import {diagnostics} from "jeg"; export default class extends View {render(){return String(diagnostics.summary().errors)}}')
    invoke("mod", "check", mod)
    (mod / "mod.json").write_text('{"name":"Probe"}')
    assert "diagnostics.read" in invoke("mod", "check", mod, code=1)
    assert not profile.exists()
    assert invoke("commands", "host.snapshot")["id"] == "host.snapshot"
    invoke("commands", "unknown", code=1)


def terminals(root):
    home = root / "core"
    os.environ["JEG_CORE_HOME"] = str(home)
    invoke("terminal", "list", code=3)
    invoke("terminal", "kill", "missing:t1", code=3)
    service = subprocess.Popen([bin_dir / "jegd"])
    try:
        for _ in range(100):
            if (home / "core.sock").exists():
                break
            time.sleep(.05)
        reply = invoke("terminal", "run", "--", "/bin/cat")
        target = "local:" + reply["reply"]["Frame"]["info"]["address"]
        invoke("terminal", "label", target, "test=yes")
        assert invoke("terminal", "list")["reply"]["List"][0]["labels"]["test"] == "yes"
        invoke("terminal", "send", target, "probe\n")
        for _ in range(50):
            if b"probe" in bytes(invoke("terminal", "read", target)["reply"]["Frame"]["bytes"]):
                break
            time.sleep(.05)
        else:
            raise AssertionError("missing output")
        invoke("terminal", "wait", target, "--timeout", "0", code=1)
        invoke("terminal", "kill", target)
        assert invoke("terminal", "wait", target)["status"] == "Killed"
    finally:
        service.terminate()
        service.wait(timeout=5)


def windows(root):
    processes = []
    try:
        for name in ["one", "two"]:
            profile = root / name
            profile.mkdir()
            processes.append(subprocess.Popen([bin_dir / "zed", "--user-data-dir", profile, profile]))
        for name in ["one", "two"]:
            profile = root / name
            for _ in range(100):
                if list(profile.glob("zed-*.sock")):
                    break
                time.sleep(.1)
            for _ in range(100):
                listing = invoke("app", "list", "--profile", profile)
                if listing["windows"]:
                    break
                time.sleep(.1)
            assert Path(listing["profile"]) == profile
            window = listing["windows"][0]["window"]
            selectors = ["--profile", profile, "--window", window]
            assert invoke("app", "status", *selectors)["window"] == window
            invoke("app", "do", "host.snapshot", '{"topic":"window"}', *selectors)
            invoke("app", "status", "--profile", profile, "--window", "invalid", code=1)
        output = root / "frame.png"
        frame = invoke("screenshot", output, *selectors)
        assert frame["path"] == str(output)
        assert frame["width"] > 0 and frame["height"] > 0
        assert output.stat().st_size > 1024
        try:
            from PIL import Image
        except ImportError:
            pass
        else:
            with Image.open(output) as png:
                assert png.size == (frame["width"], frame["height"])
                assert png.getcolors(32) is None, "expected painted UI, got a blank frame"
        invoke("screenshot", output, *selectors, code=1)
        assert output.read_bytes().startswith(b"\x89PNG\r\n\x1a\n")
    finally:
        for process in processes:
            process.terminate()
            process.wait(timeout=10)


with tempfile.TemporaryDirectory(prefix="jeg25-") as directory:
    root = Path(directory).resolve()
    if "--terminal-only" not in sys.argv:
        offline(root)
    if sys.platform == "linux":
        terminals(root)
    if "--windows" in sys.argv:
        windows(root)
