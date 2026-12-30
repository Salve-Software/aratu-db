#!/usr/bin/env python3
"""Reloads an app that never stops writing, on Android, and checks that no write was lost.

    python3 -B scripts/test_reload.py <device> [--aratu <folder>]

<device> is a name that `aratu devices` lists. The tool of Aratu has to be in the path, or in `ARATU_TOOL`. With `--aratu` the
app takes Aratu from this folder: version 0.1.2 cannot run an app on Android that takes it from GitHub.
"""

import argparse
import collections
import os
import pathlib
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
ENGINE = ROOT / "crates/aratu-db-engine"
# The tool does not watch files in a folder that is called `target`.
APP = pathlib.Path(tempfile.gettempdir()) / "aratu-db-reload-app"
IDENTIFIER = "dev.aratu.db.reloading"
ADB = pathlib.Path(os.environ.get("ANDROID_HOME", pathlib.Path.home() / "Library/Android/sdk")) / "platform-tools/adb"
VERSIONS = 5
ROWS = 20
LAST_ROWS = 150 * ROWS


def prepare(aratu):
    shutil.copytree(ENGINE / "tests/reload-app", APP, dirs_exist_ok=True, ignore=shutil.ignore_patterns("target"))
    manifest = APP / "Cargo.toml"
    text = manifest.read_text().replace('path = "../.."', f'path = "{ENGINE}"')
    if aratu:
        text += f'\n[patch."https://github.com/Salve-Software/aratu"]\naratu = {{ path = "{aratu}/crates/aratu" }}\n'
    manifest.write_text(text)
    write_version(0)


def write_version(version):
    source = APP / "src/lib.rs"
    source.write_text(re.sub(r"const VERSION: i64 = \d+;", f"const VERSION: i64 = {version};", source.read_text()))


class Tool:
    """`aratu run`, and what it prints."""

    def __init__(self, device):
        tool = os.environ.get("ARATU_TOOL", "aratu")
        environment = {**os.environ, "CARGO_TARGET_DIR": str(ROOT / "target")}
        self.process = subprocess.Popen([tool, "run", device], cwd=APP, env=environment, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        self.lines = []
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.append(line.rstrip())

    def wait_for(self, word, count, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if sum(line.strip().startswith(word) for line in self.lines) >= count:
                return
            if self.process.poll() is not None:
                break
            time.sleep(0.2)
        sys.exit("\n".join(self.lines[-25:]) + f"\n`aratu run` did not print `{word}`")


def on_device(*command, **options):
    return subprocess.run([ADB, "exec-out", "run-as", IDENTIFIER, *command], capture_output=True, **options).stdout


def kill_app():
    process = subprocess.run([ADB, "shell", "pidof", IDENTIFIER], capture_output=True, text=True).stdout.strip()
    on_device("kill", "-9", process)
    time.sleep(1)


def pull(folder):
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    found = on_device("find", ".", "-name", "reload.db*", text=True).split()
    directory = str(pathlib.PurePosixPath(found[0]).parent)
    for name in [*(pathlib.PurePosixPath(path).name for path in found), "confirmed.txt"]:
        (folder / name).write_bytes(on_device("cat", f"{directory}/{name}"))


def problems_in(folder):
    database = sqlite3.connect(folder / "reload.db")
    integrity = database.execute("PRAGMA integrity_check").fetchone()[0]
    if integrity != "ok":
        yield f"the file is damaged: {integrity.splitlines()[0]}"
        return
    rows = lambda is_last: dict(database.execute("SELECT version, count(*) FROM writes WHERE is_last = ? GROUP BY 1", (is_last,)))
    written, last = rows(0), rows(1)
    notes = (folder / "confirmed.txt").read_text().splitlines()
    confirmed = collections.Counter(int(note.split()[1]) for note in notes if note.startswith("confirmed"))
    yield from (note for note in notes if note.startswith("failed"))
    for version in range(VERSIONS + 1):
        expected = confirmed[version] * ROWS
        print(f"version {version}: {expected:6} rows confirmed, {written.get(version, 0):6} in the file, {last.get(version, 0):5} after its end")
        if not expected:
            yield f"version {version} wrote nothing"
        if written.get(version, 0) < expected:
            yield f"version {version} lost {expected - written.get(version, 0)} rows"
        if version < VERSIONS and last.get(version, 0) != LAST_ROWS:
            yield f"version {version} lost what it wrote at its end"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("device")
    parser.add_argument("--aratu", type=pathlib.Path)
    asked = parser.parse_args()
    prepare(asked.aratu and asked.aratu.resolve())
    tool = Tool(asked.device)
    try:
        tool.wait_for("Running", 1, 600)
        for version in range(1, VERSIONS + 1):
            time.sleep(3)
            write_version(version)
            tool.wait_for("Reloaded", version, 60)
        time.sleep(3)
        kill_app()
    finally:
        tool.process.terminate()
    pull(APP / "pulled")
    found = list(problems_in(APP / "pulled"))
    sys.exit("\n".join(found) if found else None)


if __name__ == "__main__":
    main()
