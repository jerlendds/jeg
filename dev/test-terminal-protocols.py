"""Compare native PTY and Linux service transport. Run with the directory containing ja and jegd."""
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import time

OUTPUT = (
    "\x1b[?1049h\x1b[?2004h\x1b[>11uA界e\u0301"
    "\x1b_Ga=T,f=24,s=1,v=1,i=42;////\x1b\\"
    "\x1b_Ga=p,i=42,U=1,c=1,r=1;\x1b\\"
    "\x1b[38;5;42m\U0010eeee\u0305\u0305\x1b[0m"
).encode()
KEYS = b"\x1b[97u\x1b[97;1:3u"
END = b"\x1b[<u\x1b[?1049l"
CHILD = f"""
import os, tty
tty.setraw(0)
os.write(1, {OUTPUT!r})
data = b''
while len(data) < {len(KEYS)}:
    data += os.read(0, 128)
os.write(1, data.hex().encode() + {END!r})
"""
COMMAND = [sys.executable, "-c", CHILD]
EXPECTED = OUTPUT + KEYS.hex().encode() + END


def native():
    master, slave = pty.openpty()
    try:
        with subprocess.Popen(COMMAND, stdin=slave, stdout=slave) as child:
            try:
                data = b""
                while len(data) < len(EXPECTED):
                    if not select.select([master], [], [], 3)[0]:
                        raise TimeoutError(data)
                    data += os.read(master, 4096)
                    if data == OUTPUT:
                        os.write(master, KEYS)
                assert data == EXPECTED, data
            finally:
                child.kill()
    finally:
        os.close(master)
        os.close(slave)


def service(directory, home):
    env = dict(os.environ, JEG_CORE_HOME=home)

    def ja(*args):
        return subprocess.check_output([directory / "ja", *args], env=env, timeout=5)

    with subprocess.Popen([directory / "jegd", "serve"], env=env) as daemon:
        try:
            address = ja("run", "--keep", "--", *COMMAND).decode().strip()
            for expected in (OUTPUT, EXPECTED):
                for _ in range(100):
                    data = ja("read", address)
                    if data == expected:
                        break
                    time.sleep(0.02)
                else:
                    raise AssertionError(data)
                if expected == OUTPUT:
                    ja("send", address, KEYS.decode())
        finally:
            daemon.terminate()


if __name__ == "__main__":
    native()
    print("Native PTY passed")
    with tempfile.TemporaryDirectory() as home:
        service(Path(sys.argv[1]).resolve(), home)
    print("Service PTY passed")
