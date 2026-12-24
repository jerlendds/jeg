"""Exercise the real jegd installer with a private home and a fake user manager.

Run python3 tests/service.py /path/to/target/debug on Linux.
"""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import sys
import tempfile


def stop(home):
    marker = home / "service.pid"
    if not marker.exists():
        return
    pid = int(marker.read_text())
    marker.unlink()
    try:
        fd = os.pidfd_open(pid)
    except ProcessLookupError:
        return
    try:
        if not select.select([fd], [], [], 0)[0]:
            assert Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")[0] == os.fsencode(
                home / ".local/libexec/jeg/jegd")
            signal.pidfd_send_signal(fd, signal.SIGTERM)
            assert select.select([fd], [], [], 4)[0]
    finally:
        os.close(fd)


def manager(args):
    home = Path.home()
    assert args[0] == "--user"
    args = [arg for arg in args if arg not in ("--user", "--no-ask-password", "--no-pager")]
    unit = Path(os.environ["XDG_CONFIG_HOME"]) / "systemd/user/jegd.service"
    enabled = home / "enabled"
    marker = home / "service.pid"
    with (home / "actions").open("a") as log:
        print(" ".join(args), file=log)
    if args[0] == "show":
        if os.environ.get("TEST_FOREIGN_UNIT"):
            print("FragmentPath=/usr/lib/systemd/user/jegd.service")
            return
        print("FragmentPath=" + (str(unit) if unit.exists() else ""))
        print("LoadState=" + ("loaded" if unit.exists() else "not-found"))
        print("UnitFileState=" + ("enabled" if enabled.exists() else "disabled"))
        print("ActiveState=" + ("active" if marker.exists() else "inactive"))
        print("MainPID=" + (marker.read_text() if marker.exists() else "0"))
        return
    if args == ["daemon-reload"]:
        return
    if args == ["disable", "--now", "jegd.service"]:
        stop(home)
        enabled.unlink(missing_ok=True)
        return
    if args == ["restart", "jegd.service"]:
        stop(home)
    elif args == ["enable", "--now", "jegd.service"]:
        enabled.touch()
    else:
        assert args == ["start", "jegd.service"]
    if not marker.exists():
        assert "ExecStart=%h/.local/libexec/jeg/jegd serve --managed" in unit.read_text()
        daemon = subprocess.Popen([home / ".local/libexec/jeg/jegd", "serve", "--managed"],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                  stderr=subprocess.DEVNULL, start_new_session=True)
        marker.write_text(str(daemon.pid))


if Path(__file__).name == "systemctl":
    manager(sys.argv[1:])
    sys.exit(0)


bins = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as root:
    home = Path(root) / "test home"
    tools = home / "tools"
    tools.mkdir(parents=True)
    controller = tools / "systemctl"
    controller.write_text(f"#!{sys.executable}\n" + Path(__file__).read_text())
    controller.chmod(0o700)
    editor = tools / "jegd"
    shutil.copy2(bins / "jegd", editor)
    installed = home / ".local/libexec/jeg/jegd"
    unit = home / "config/systemd/user/jegd.service"
    link = home / ".local/bin/jegd"
    actions = home / "actions"
    env = dict(os.environ, PATH=f"{tools}:/usr/bin", HOME=str(home),
               SHELL="/bin/sh", XDG_CONFIG_HOME=str(home / "config"),
               XDG_RUNTIME_DIR=root, DBUS_SESSION_BUS_ADDRESS=f"unix:path={root}/unused")
    for name in ("JEG_CORE_HOME", "JEG_TERMINAL", "JEG_TERMINAL_SERVICE"):
        env.pop(name, None)

    def run(*args, check=True):
        return subprocess.run(args, check=check, timeout=10, capture_output=True,
                              text=True, env=env, cwd=home).stdout.strip()

    def ja(*args):
        return run(bins / "ja", *args)

    def install():
        return run(editor, "install")

    def rejected():
        result = subprocess.run([editor, "install"], timeout=8, capture_output=True, env=env)
        assert result.returncode != 0 and result.stderr

    try:
        env["JEG_CORE_HOME"] = str(home / "isolated")
        rejected()
        assert not actions.exists() and not installed.exists()
        env.pop("JEG_CORE_HOME")
        unit.parent.mkdir(parents=True)
        unit.write_text("# Hand-written service\n")
        rejected()
        assert unit.read_text() == "# Hand-written service\n" and not actions.exists()
        unit.unlink()
        unit.symlink_to("/dev/null")
        rejected()
        assert unit.is_symlink()
        unit.unlink()
        env["TEST_FOREIGN_UNIT"] = "1"
        rejected()
        assert not installed.exists() and not link.is_symlink() and not unit.exists()
        env.pop("TEST_FOREIGN_UNIT")
        with ThreadPoolExecutor(2) as pool:
            results = list(pool.map(lambda _: install(), range(2)))
        assert actions.read_text().count("enable --now jegd.service") == 1
        assert installed.read_bytes() == editor.read_bytes() and link.samefile(installed)
        assert "WantedBy=default.target" in unit.read_text() and "listen" not in unit.read_text()
        pid = ja("ready")
        assert all(pid in result for result in results)
        assert (home / "service.pid").read_text() == pid
        original = installed.stat().st_ino, unit.stat().st_ino
        actions.write_text("")
        install()
        assert original == (installed.stat().st_ino, unit.stat().st_ino)
        assert all(line.startswith("show ") for line in actions.read_text().splitlines())
        (home / "enabled").unlink()
        install()
        assert (home / "enabled").exists() and ja("ready") == pid
        print("First install, disabled service repair, repeated launch and profile isolation passed")

        installer = tools / "installer"
        editor.rename(installer)
        editor.write_text("#!/bin/sh\necho 99\n")
        editor.chmod(0o700)
        result = subprocess.run([installer, "install"], timeout=8, capture_output=True, env=env)
        assert result.returncode != 0 and b"terminal protocol" in result.stderr
        assert installed.stat().st_ino == original[0] and ja("ready") == pid
        installer.replace(editor)
        print("Rejected incompatible replacement without disturbing the running service")

        shell = ja("run", "--keep")
        with editor.open("ab") as executable:
            executable.write(b"new-build")
        assert "restart daemon" in install()
        assert installed.stat().st_ino != original[0]
        assert installed.read_bytes() == editor.read_bytes()
        fd = os.pidfd_open(int(pid))
        try:
            assert not select.select([fd], [], [], 1.2)[0]
            assert ja("ready") == pid
            ja("send", shell, "echo still-here\n")
            ja("kill", shell)
            assert select.select([fd], [], [], 4)[0]
        finally:
            os.close(fd)
        # The stub has no restart policy. ja should start the enabled unit.
        stop(home)
        actions.write_text("")
        assert ja("ready") != pid
        assert "start jegd.service" in actions.read_text()
        assert "Killed" in ja("ls")
        print("Atomic update preserved a live shell and switched after its last tab closed")

        link.unlink()
        link.write_text("unrelated")
        install()
        run(editor, "uninstall")
        assert not unit.exists() and not installed.exists() and not (home / "enabled").exists()
        assert link.read_text() == "unrelated"
        assert (home / ".local/state/jeg/core-v1/sessions.json").exists()
        print("User service removal preserved other commands and the session journal")
    finally:
        stop(home)
