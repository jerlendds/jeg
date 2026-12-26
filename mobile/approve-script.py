"""Print the mobile-mod-permissions.json entry for a reviewed mod and scripts."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("screen")
parser.add_argument("scripts", nargs="+")
parser.add_argument("--root", type=Path, default=Path.home()/".config/jeg/mods/mobile")
args = parser.parse_args()
if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", args.screen):
    parser.error("Invalid screen name")
folder = args.root/args.screen
if folder.is_symlink():
    parser.error("Use a real screen directory")
view = next((p for p in [args.root/(args.screen+".js"), folder/"View.js", folder/"main.js"]
             if p.is_file() and not p.is_symlink()), None)
if not view:
    parser.error("No mobile screen found")


def digest(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 65536:
        parser.error(f"Expected a regular file up to 64 KiB: {path}")
    return base64.urlsafe_b64encode(hashlib.sha256(path.read_bytes()).digest()).decode().rstrip("=")


scripts = {}
for name in args.scripts:
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}\.(py|sh)", name):
        parser.error("Expected a .py or .sh filename")
    scripts[name] = digest(folder/name)
print(json.dumps({args.screen: {"view": digest(view), "scripts": scripts}}, indent=2))
