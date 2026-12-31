#!/usr/bin/env python3
"""Runs the tests inside of iOS, in a simulator without a window, which is made for this and deleted afterwards.

    python3 -B scripts/test_ios.py [<version>]    in the oldest iOS that is installed, or in this one, as 18 or 18.3
"""

import json
import os
import subprocess
import sys

TARGET = "aarch64-apple-ios-sim"
TESTS = ["cargo", "test", "--workspace", "--all-features", "--no-fail-fast", "--lib", "--bins", "--tests", "--target", TARGET]


def simctl(*arguments):
    return subprocess.run(["xcrun", "simctl", *arguments], check=True, stdout=subprocess.PIPE, text=True).stdout.strip()


def installed(version):
    """Every iOS that begins with these numbers, the oldest one first."""
    numbers = lambda text: [int(number) for number in text.split(".") if number]
    wanted = numbers(version)
    listed = json.loads(simctl("list", "--json", "runtimes"))["runtimes"]
    found = [one for one in listed if one["platform"] == "iOS" and one["isAvailable"] and numbers(one["version"])[: len(wanted)] == wanted]
    return sorted(found, key=lambda one: numbers(one["version"]))


def main():
    version = "".join(sys.argv[1:2])
    found = installed(version)
    if not found:
        sys.exit(f"There is no iOS {version} here. Xcode has more of them in its settings, under Components.")
    system = found[0]
    phone = next(kind for kind in system["supportedDeviceTypes"] if kind["productFamily"] == "iPhone")
    print(f"iOS {system['version']} on an {phone['name']}", flush=True)
    device = simctl("create", "aratu-db tests", phone["identifier"], system["identifier"])
    runner = {f"CARGO_TARGET_{TARGET.upper().replace('-', '_')}_RUNNER": f"xcrun simctl spawn --standalone {device}"}
    try:
        sys.exit(subprocess.run(TESTS, env=os.environ | runner).returncode)
    finally:
        simctl("delete", device)


if __name__ == "__main__":
    main()
