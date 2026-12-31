#!/usr/bin/env python3
"""Runs many copies of the tests at once, and shows which of them fail on a computer that is busy.

    python3 -B scripts/test_busy.py [<word>] [--copies 24]    every test program, or those with this word in their name

News of other threads come late then, and in another order. That is what a slow phone does too, so a test that fails here may show
a mistake of the library.
"""

import argparse
import os
import pathlib
import re
import subprocess
import sys
import tempfile

BUILD = ["cargo", "test", "--workspace", "--all-features", "--no-run"]
PROGRAM = re.compile(r"Executable .*\((.+)\)")
# It only runs within cargo, and has no threads.
LEFT_OUT = "aratu_db_macros"


def programs(word):
    told = subprocess.run(BUILD, stderr=subprocess.PIPE, text=True, check=True).stderr
    return [program for program in PROGRAM.findall(told) if word in program and LEFT_OUT not in program]


def start(program, folder):
    folder.mkdir(parents=True)
    log = open(folder / "log", "w+")
    # Where a program of a Mac and one of Linux keep their files.
    homes = {"CFFIXED_USER_HOME": str(folder), "XDG_DATA_HOME": str(folder)}
    return subprocess.Popen([program], env=os.environ | homes, stdout=log, stderr=log), log


def failures(program, copies, folder):
    running = [start(program, folder / str(number)) for number in range(copies)]
    for process, log in running:
        process.wait()
        log.seek(0)
        text = log.read()
        log.close()
        if process.returncode:
            yield re.findall(r"^---- .* ----\n\n(?:.+\n){1,6}", text, re.M) or [text[-2000:]]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("word", nargs="?", default="")
    parser.add_argument("--copies", type=int, default=24)
    asked = parser.parse_args()
    has_failed = False
    with tempfile.TemporaryDirectory() as folder:
        for program in programs(asked.word):
            name = pathlib.Path(program).name
            failed = list(failures(program, asked.copies, pathlib.Path(folder) / name))
            print(f"{name.rpartition('-')[0]}: {len(failed)} of {asked.copies} copies failed", flush=True)
            has_failed |= bool(failed)
            print("\n".join(failed[0]) if failed else "", end="\n" if failed else "")
    sys.exit(has_failed)


if __name__ == "__main__":
    main()
