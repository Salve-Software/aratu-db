#!/usr/bin/env python3
"""Syncs with a real server, the one of react-native-salve-db. It is downloaded and started for this, and deleted afterwards.
It needs Node, and a Mac, as Aratu sends no requests on Linux.

    python3 -B scripts/test_server.py [<folder of the server>]    downloads it, or copies it from there
"""

import os
import pathlib
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

REPOSITORY = "https://github.com/Salve-Software/react-native-salve-db.git"
PACKAGE = "packages/salve-db-server"
SETTINGS = {"DB_DRIVER": "pglite", "REQUIRE_AUTH": "true", "ACCESS_TOKEN_TTL_MS": "3000"}
TESTS = ["cargo", "test", "--package", "aratu-db", "--features", "sync", "--test", "sync", "reference::", "--", "--nocapture"]
LONGEST_START = 60


def downloaded(folder):
    subprocess.run(["git", "clone", "--quiet", "--depth", "1", REPOSITORY, str(folder)], check=True)
    return folder / PACKAGE


def free_port():
    with socket.socket() as probe:
        probe.bind(("", 0))
        return probe.getsockname()[1]


def wait_for(server, address):
    until = time.monotonic() + LONGEST_START
    while time.monotonic() < until:
        if server.poll() is not None:
            sys.exit("The server ended before it answered.")
        try:
            urllib.request.urlopen(address, timeout=5).close()
            return
        except urllib.error.HTTPError:
            return
        except OSError:
            time.sleep(0.2)
    sys.exit(f"The server did not answer in {LONGEST_START} seconds.")


def main():
    with tempfile.TemporaryDirectory() as temporary:
        folder = pathlib.Path(temporary)
        source = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else downloaded(folder / "repository")
        package = folder / "server"
        shutil.copytree(source, package, ignore=shutil.ignore_patterns("node_modules", "dist", ".env"))
        subprocess.run(["npm", "install", "--no-audit", "--no-fund", "--loglevel=error"], cwd=package, check=True)
        port = free_port()
        address = f"http://localhost:{port}"
        settings = os.environ | SETTINGS | {"PORT": str(port)}
        command = [str(package / "node_modules/.bin/tsx"), "src/index.ts"]
        with open(folder / "log", "w") as log:
            server = subprocess.Popen(command, cwd=package, env=settings, stdout=log, stderr=log)
        try:
            wait_for(server, f"{address}/users")
            result = subprocess.run(TESTS, env=os.environ | {"REFERENCE_SERVER": address})
        finally:
            server.terminate()
            server.wait()
    sys.exit(result.returncode)


if __name__ == "__main__":
    main()
