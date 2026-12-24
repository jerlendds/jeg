"""Run with python3 tests/live.py /path/to/target/debug on Linux."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import pty
import select
import socket
import struct
import subprocess
import sys
import termios
import tempfile
import time

bins = Path(sys.argv[1]).resolve()


def ja(*args, check=True):
    return subprocess.run([bins / "ja", *args], env=env, timeout=3, check=check,
                          capture_output=True, text=True)


def start():
    daemon = subprocess.Popen([bins / "jegd"], env=env)
    for _ in range(100):
        if ja("ls", check=False).returncode == 0:
            return daemon
        time.sleep(0.02)
    daemon.kill()
    raise AssertionError("service did not start")


def info(address):
    return next(t for t in json.loads(ja("ls").stdout) if t["address"] == address)


def attach(address):
    master, slave = pty.openpty()
    relay = subprocess.Popen([bins / "ja", "attach", address], env=env,
                             stdin=slave, stdout=slave)
    os.close(slave)
    try:
        assert select.select([master], [], [], 2)[0]
        assert b"original" in os.read(master, 4096)
    finally:
        os.close(master)
        relay.wait(timeout=2)


with tempfile.TemporaryDirectory() as home:
    env = dict(os.environ, JEG_CORE_HOME=home, SHELL="/bin/sh")
    env.pop("JEG_TERMINAL", None)
    assert ja("ls", check=False).returncode
    daemon = start()
    try:
        with socket.socket(socket.AF_UNIX) as peer:
            peer.connect(str(Path(home, "core.sock")))
            msg = b'[99,"List"]'
            peer.sendall(struct.pack(">I", len(msg)) + msg)
            length, = struct.unpack(">I", peer.recv(4))
            assert "Err" in json.loads(peer.recv(length))[1]
        assert subprocess.run([bins / "jegd"], env=env, capture_output=True,
                              timeout=2).returncode
        address = ja("run", "--keep", "--cwd", home, "--label", "jeg.tab=abc",
                     "--", "/bin/sh", "-c", "echo original >> marker; echo original; exec cat").stdout.strip()
        pid = info(address)["pid"]
        attach(address)
        ja("send", address, "still here\n")
        attach(address)
        assert info(address)["pid"] == pid
        assert ja("read", address, "--lines", "1").stdout.strip() == "still here"
        ja("label", address, "jeg.space=demo")
        ja("keep", address)
        ja("keep", address)
        assert "still here" in ja("read", address).stdout
        env["JEG_TERMINAL"] = address
        child = ja("run", "--", "sleep", "60").stdout.strip()
        independent = ja("run", "--outlive-parent", "--", "sleep", "60").stdout.strip()
        assert info(child)["parent"] == address
        assert info(independent)["outlive_parent"]
        env.pop("JEG_TERMINAL")
        exited = ja("run", "--keep", "--", "sh", "-c", "exit 7").stdout.strip()
        assert ja("wait", exited).stdout.strip() == "Exited(7)"
        killed = ja("run", "--keep").stdout.strip()
        ja("kill", killed)
        parked = ja("run", "--keep").stdout.strip()
        ja("park", parked)
        daemon.kill()
        daemon.wait(timeout=2)
        daemon = start()
        assert info(address)["status"] == "Recovered"
        assert info(address)["cwd"] == home
        assert info(address)["labels"]["jeg.tab"] == "abc"
        assert info(address)["pid"] != pid
        assert info(address)["labels"]["jeg.space"] == "demo"
        assert info(child)["status"] == "Lost"
        assert info(independent)["status"] == "Lost"
        assert info(exited)["status"] == {"Exited": 7}
        assert info(killed)["status"] == "Killed"
        assert info(parked)["status"] == "Lost"
        assert Path(home, "marker").read_text() == "original\n"
        assert "original" not in Path(home, "sessions.json").read_text()
        env["JEG_TERMINAL"] = address
        child = ja("run", "--", "sleep", "60").stdout.strip()
        independent = ja("run", "--outlive-parent", "--", "sleep", "60").stdout.strip()
        ja("kill", address)
        assert info(child)["status"] == "Killed"
        assert info(independent)["status"] == "Running"
        ja("kill", independent)
        env.pop("JEG_TERMINAL")
        stubborn = ja("run", "--", "sh", "-c", "trap '' HUP TERM; exec sleep 90").stdout.strip()
        stubborn_pid = info(stubborn)["pid"]
    finally:
        daemon.terminate()
        daemon.wait(timeout=2)
    assert daemon.returncode == 0
    assert not Path("/proc", str(stubborn_pid)).exists()


def shell_output(*args, marker="identity", expected):
    master, slave = pty.openpty()
    relay = subprocess.Popen([bins / "ja", "shell", *args], env=env,
                             stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    try:
        command = f"""printf '{marker}=%s/%s\\n' "$JEG_TERMINAL" "$$"\n"""
        os.write(master, command.encode())
        output = b""
        deadline = time.monotonic() + 4
        while expected not in output:
            remaining = deadline - time.monotonic()
            assert remaining > 0 and select.select([master], [], [], remaining)[0], output
            output += os.read(master, 4096)
        return output
    finally:
        os.close(master)
        relay.wait(timeout=3)


with tempfile.TemporaryDirectory() as home:
    env = dict(os.environ, JEG_CORE_HOME=home, SHELL="/bin/sh")
    env.pop("JEG_TERMINAL", None)
    clients = [subprocess.Popen([bins / "ja", "ready"], env=env, stdout=subprocess.PIPE)
               for _ in range(2)]
    pids = [int(client.communicate(timeout=4)[0]) for client in clients]
    try:
        assert pids[0] == pids[1]
        assert json.loads(ja("ls").stdout) == []
        shell_output(expected=b"identity=t1/")
        session, = json.loads(ja("ls").stdout)
        assert session["keep"] and session["status"] == "Running"
        with ThreadPoolExecutor(2) as pool:
            checks = [pool.submit(shell_output, session["address"], marker=marker,
                                  expected=f'{marker}=t1/{session["pid"]}'.encode())
                      for marker in ("first", "second")]
            for check in checks:
                check.result()
        assert json.loads(ja("ls").stdout) == [session]
        ja("park", "t1")
        assert info("t1")["pid"] == session["pid"]
        ja("keep", "t1")
    finally:
        for pid in set(pids):
            handle = os.pidfd_open(pid)
            try:
                os.kill(pid, 15)
                assert select.select([handle], [], [], 3)[0]
            finally:
                os.close(handle)

with tempfile.TemporaryDirectory() as home:
    # A broken journal makes the real daemon exit before it can answer Ready.
    Path(home, "sessions.json").write_text("invalid")
    env["JEG_CORE_HOME"] = home
    output = shell_output(expected=b"identity=/")
    assert b"Using native terminal because jegd failed" in output
    assert ja("ls", check=False).returncode

with tempfile.TemporaryDirectory() as home, socket.socket(socket.AF_UNIX) as listener:
    env["JEG_CORE_HOME"] = home
    listener.bind(str(Path(home, "core.sock")))
    listener.listen()
    listener.settimeout(3)
    client = subprocess.Popen([bins / "ja", "ready"], env=env, stderr=subprocess.PIPE)
    peer, _ = listener.accept()
    with peer:
        peer.settimeout(2)
        length, = struct.unpack(">I", peer.recv(4, socket.MSG_WAITALL))
        assert json.loads(peer.recv(length, socket.MSG_WAITALL)) == [1, "Ready"]
        reply = b'[99,{"Ok":{"Ready":123}}]'
        peer.sendall(struct.pack(">I", len(reply)) + reply)
    assert b"incompatible jegd" in client.communicate(timeout=3)[1]
    assert client.returncode != 0

# Shell restart keeps the stream and address, and never replays a command.
# The same interactive relay also follows a kept session across daemon restart.
with tempfile.TemporaryDirectory() as home:
    env = dict(os.environ, JEG_CORE_HOME=home, SHELL="/bin/sh")
    env.pop("JEG_TERMINAL", None)
    daemon = start()
    master, slave = pty.openpty()
    relay = None

    def receive_until(expected):
        output = b""
        until = time.monotonic() + 5
        while expected not in output:
            remaining = until - time.monotonic()
            assert remaining > 0 and select.select([master], [], [], remaining)[0], output
            output += os.read(master, 4096)
        return output

    try:
        folder = Path(home, "shell dir")
        folder.mkdir()
        address = ja("run", "--keep", "--cwd", str(folder), "--label", "purpose=test", "--",
                     "sh", "-c", "echo original >> marker; echo ready; exec cat").stdout.strip()
        other = ja("run", "--keep").stdout.strip()
        before = info(address)["pid"]
        other_pid = info(other)["pid"]
        termios.tcsetwinsize(slave, (32, 116))
        relay = subprocess.Popen([bins / "ja", "attach", address], stdin=slave,
                                 stdout=slave, env=env)
        receive_until(b"ready")
        time.sleep(.1)
        ja("restart", address)
        receive_until(b"\x1bc")
        fresh = info(address)
        assert fresh["pid"] != before and fresh["status"] == "Running"
        assert fresh["labels"]["purpose"] == "test" and fresh["keep"]
        assert info(other)["pid"] == other_pid
        assert b"ready" not in ja("read", address).stdout.encode()
        os.write(master, b"stty size; pwd; printf 'shell-%s\\n' \"$JEG_TERMINAL\"\n")
        result = receive_until(b"shell-t1")
        assert b"32 116" in result and str(folder).encode() in result, result
        assert (folder / "marker").read_text() == "original\n"
        daemon.terminate()
        daemon.wait(timeout=2)
        os.write(master, b"touch should-not-replay\n")
        daemon = start()
        receive_until(b"\x1bc")
        os.write(master, b"printf 'back-%s\\n' \"$JEG_TERMINAL\"\n")
        receive_until(b"back-t1")
        assert not (folder / "should-not-replay").exists()
        assert info(address)["status"] == "Recovered"
        assert info(address)["pid"] != fresh["pid"]
        ja("kill", address)
        assert relay.wait(timeout=3) == 0
        assert ja("restart", address, check=False).returncode
        print("In-place shell restart, resize, daemon reconnect and stale input rejection passed")
    finally:
        os.close(master)
        os.close(slave)
        if relay and relay.poll() is None:
            relay.terminate()
            relay.wait(timeout=3)
        daemon.terminate()
        daemon.wait(timeout=3)
