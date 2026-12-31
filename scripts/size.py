#!/usr/bin/env python3
"""Tells how much larger an app gets by aratu-db, and by each of its features.

    python3 -B scripts/size.py                 on this computer
    python3 -B scripts/size.py android ios     on phones: with the tool of Aratu, and with Xcode

The tool has to be in the path, or in `ARATU_TOOL`. The first run on a platform takes some minutes.
"""

import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = ROOT / "target/size"
IOS = "aarch64-apple-ios"
# Each has the ones before it, but for the last, which is beside the sync.
WAYS = {"without a database": "", "with aratu-db": "database", "and `sync`": "sync", "and `background`": "background", "with `studio`, not `sync`": "studio"}


def prepare(folder, feature):
    """A copy of the app with this feature, as the tool of Aratu builds an app only with what is on by default."""
    shutil.copytree(ROOT / "bench/size-app", folder, dirs_exist_ok=True)
    manifest = folder / "Cargo.toml"
    text = manifest.read_text().replace('path = "../../crates/aratu-db"', f'path = "{ROOT}/crates/aratu-db"')
    manifest.write_text(re.sub(r"^default = .*$", f'default = ["{feature}"]' if feature else "default = []", text, flags=re.M))


def run(*command, cwd):
    environment = os.environ | {"CARGO_TARGET_DIR": str(TARGET)}
    done = subprocess.run(command, cwd=cwd, env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if done.returncode:
        sys.exit(done.stderr[-3000:])
    return done.stdout


def size_on(platform, app):
    if platform == "android":
        built = run(os.environ.get("ARATU_TOOL", "aratu"), "build", "android", cwd=app).split()[-1]
        with zipfile.ZipFile(built) as package:
            return sum(entry.file_size for entry in package.infolist() if entry.filename.endswith(".so"))
    target = ["--target", IOS] if platform == "ios" else []
    run("cargo", "build", "--quiet", "--release", *target, cwd=app)
    return (TARGET / (IOS if target else "") / "release/size-app").stat().st_size


def main():
    platforms = sys.argv[1:] or ["this computer"]
    print("| | " + " | ".join(platforms) + " |\n| --- |" + " ---: |" * len(platforms))
    with tempfile.TemporaryDirectory() as folder:
        app = pathlib.Path(folder)
        for name, feature in WAYS.items():
            prepare(app, feature)
            sizes = [size_on(platform, app) for platform in platforms]
            print(f"| {name} | " + " | ".join(f"{size:,}" for size in sizes) + " |", flush=True)


if __name__ == "__main__":
    main()
