"""Run with python3 smoke.py /path/to/target/debug after building cli and zed."""
import base64
import json
from pathlib import Path
import subprocess
import sys
import tempfile

cli = Path(sys.argv[1]).resolve() / "cli"


def invoke(*args, answers="", success=True):
    result = subprocess.run(
        [cli, "mod", *args, "--profile", profile],
        input=answers, capture_output=True, text=True, timeout=45,
    )
    assert (result.returncode == 0) == success, result
    reply = json.loads(result.stdout)
    assert reply["ok"] == success, reply
    return reply.get("value", reply.get("error"))


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    profile = base / "profile"
    config = profile / "config"
    (config / "mods/notes").mkdir(parents=True)
    (config / "layouts").mkdir()
    (config / "layouts/demo.json").write_text("original")
    grants = config / "ui-mod-permissions.json"
    grants.write_text('{"notes-2":["effects.run","files.read"]}')
    keys = config / "keys.json"
    original = {"global": {"f8": "app.palette"}}
    keys.write_text(json.dumps(original))

    folder = base / "demo"
    mod = folder / "mods/notes"
    mod.mkdir(parents=True)
    (mod / "mod.json").write_text('{"name":"Notes","permissions":["files.read","effects.run"]}')
    (mod / "icon.txt").write_text("example")
    (folder / "RECIPE.md").write_text('throw Error("metadata should never execute")')
    (folder / "keys.json").write_text(json.dumps({
        key: {"mod": "notes", "command": "show"} for key in ["f8", "f9"]
    }))
    (folder / "layout.json").write_text(json.dumps({"title": "Demo", "root": {
        "id": "stack", "type": "stack", "header": {"mod": "notes", "props": {
            "asset": "mods/notes/icon.txt", "selfOverlay": "notes",
        }}, "children": [{"id": "editor", "type": "block", "content": {"tab": "active"}}],
    }}))
    png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
    (folder / "preview.png").write_bytes(png)
    main = mod / "main.js"
    main.write_text("throw Error('bad mod')")
    review = invoke("review", folder)
    assert review["mods"] == {"notes": "notes-3"}
    assert "process" in review["hostEffects"]["notes-3"]
    invoke("install", folder, answers="yes\n", success=False)
    assert not list((config / ".packages").iterdir())
    assert not (config / "mods/notes-3").exists()
    main.write_text('import {View,div} from "gpui-kit"; export default class extends View {render(){return div().child("test")}}')
    archive = base / "download.jeg"
    invoke("export", folder, archive)
    invoke("preview", archive, base / "check.png")
    assert (base / "check.png").read_bytes() == png
    invoke("install", archive, answers="no\n", success=False)
    invoke("install", archive, answers="yes\nyes\nno\n")
    layout = config / "layouts/demo-2.json"
    header = json.loads(layout.read_text())["root"]["header"]
    assert header == {"mod": "notes-3", "props": {"asset": "mods/notes-3/icon.txt", "selfOverlay": "notes-3"}}
    merged = json.loads(keys.read_text())["global"]
    assert merged["f8"] == "app.palette" and merged["f9"]["mod"] == "notes-3"
    assert "notes-3" not in json.loads(grants.read_text())
    invoke("uninstall", "demo")
    assert not layout.exists() and not (config / "mods/notes-3").exists()
    assert (config / "layouts/demo.json").read_text() == "original"
    assert json.loads(keys.read_text()) == original
    archive.write_text('[["../outside",[]]]')
    invoke("review", archive, success=False)
    assert not (base / "outside").exists()
