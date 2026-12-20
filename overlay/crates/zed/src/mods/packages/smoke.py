"""Run with python3 smoke.py /path/to/target/debug after building cli and zed."""
import base64
import json
import os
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
    invoke("preview", folder, base / "static.png")
    assert (base / "static.png").read_bytes() == png
    review = invoke("review", folder)
    assert review["mods"] == {"notes": "notes-3"}
    assert "process" in review["hostEffects"]["notes-3"]
    invoke("install", folder, answers="yes\n", success=False)
    assert not list((config / ".packages").iterdir())
    assert not (config / "mods/notes-3").exists()
    main.write_text('import {View,div} from "gpui-kit"; export default class extends View {render(){return div().child("test")}}')
    # Convert the legacy fixture to a guide folder with two colliding mods.
    (folder / "layouts").mkdir()
    (folder / "layout.json").rename(folder / "layouts/demo.json")
    second = folder / "mods/sidebar"
    second.mkdir()
    (second / "mod.json").write_text('{"name":"Sidebar","permissions":[]}')
    (second / "main.js").write_bytes(main.read_bytes())
    (second / "icon.png").write_bytes(png)
    (config / "mods/sidebar").mkdir()
    original_icon = config / "mods/sidebar/icon.png"
    original_icon.write_bytes(b"original")
    suggestions = {"global": {"f8":"notes.show", "f9":"notes.show"},
                   "layout:demo":{"f10":"sidebar.show"}}
    (folder / "keys.json").write_text(json.dumps(suggestions))
    template = folder / "layouts/demo.json"
    layout_data = json.loads(template.read_text())
    props = layout_data["root"]["header"]["props"]
    props["other"] = {"mod":"missing", "asset":"mods/sidebar/icon.png"}
    template.write_text(json.dumps(layout_data))
    invoke("install", folder, answers="yes\n", success=False)
    assert (config / "layouts/demo.json").read_text() == "original"
    assert not (config / "layouts/demo-2.json").exists()
    props["other"]["mod"] = "sidebar"
    template.write_text(json.dumps(layout_data))
    archive = base / "download.jeg"
    # Simulate GitHub's tree and raw blob responses without network access.
    if os.name == "posix":
        fake = base / "curl"
        fake.write_text("""#!/usr/bin/env python3
import json
from pathlib import Path
import sys
root = Path(__file__).parent
endpoint = sys.argv[-1]
prefix = 'https://api.github.com/repos/owner/kits/git/'
assert endpoint.startswith(prefix)
files = sorted(p for p in (root / 'demo').rglob('*') if p.is_file())
if endpoint == prefix + 'trees/main?recursive=1':
    print(json.dumps({'truncated':False, 'tree':[
        {'mode':'100644','size':p.stat().st_size,'sha':f'{i:040x}',
         'path':str(p.relative_to(root))} for i,p in enumerate(files)]}))
else:
    assert endpoint.startswith(prefix + 'blobs/')
    if (root / 'offline').exists():
        sys.exit(22)
    sys.stdout.buffer.write(files[int(endpoint.split('/')[-1],16)].read_bytes())
""")
        fake.chmod(0o755)
        os.environ["PATH"] = str(base) + os.pathsep + os.environ["PATH"]
        url = "https://github.com/owner/kits/tree/main/demo"
        (base / "offline").touch()
        invoke("install", url, answers="yes\n", success=False)
        assert (config / "layouts/demo.json").read_text() == "original"
        assert not (config / "layouts/demo-2.json").exists()
        assert json.loads(keys.read_text()) == original
        (base / "offline").unlink()
        invoke("export", url, base / "github.jeg")
    invoke("export", folder, archive)
    if os.name == "posix":
        assert (base / "github.jeg").read_bytes() == archive.read_bytes()
    invoke("preview", archive, base / "check.png")
    assert (base / "check.png").read_bytes() == png
    invoke("install", archive, answers="no\n", success=False)
    invoke("install", archive, answers="yes\nyes\nno\n")
    layout = config / "layouts/demo-2.json"
    header = json.loads(layout.read_text())["root"]["header"]
    assert header["props"].pop("other") == {"mod":"sidebar-2","asset":"mods/sidebar-2/icon.png"}
    assert original_icon.read_bytes() == b"original"
    assert (config / "mods/sidebar-2/icon.png").read_bytes() == png
    assert json.loads(keys.read_text())["layout:demo-2"]["f10"]["mod"] == "sidebar-2"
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

    template.unlink()
    (folder / "keys.json").write_text(json.dumps({"mod:notes":{"f10":"notes.show"}}))
    source = url if os.name == "posix" else folder
    review = invoke("review", source)
    assert review["layouts"] == {}
    assert review["suggestedSections"]["mod:notes-3"]["f10"]["mod"] == "notes-3"
    before = keys.read_bytes()
    invoke("install", source, answers="yes\nno\n")
    assert keys.read_bytes() == before
    assert original_icon.read_bytes() == b"original"
    invoke("uninstall", "demo")
