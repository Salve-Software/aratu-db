#!/usr/bin/env python3
"""Refuses a commit whose message does not say what it is, as the next version is found by them.

    python3 -B scripts/check_message.py <file>          the message in this file, for the hook of git
    python3 -B scripts/check_message.py --since <commit>  those of the commits after this one
"""

import pathlib
import re
import subprocess
import sys

KINDS = "build chore ci docs feat fix perf refactor revert style test".split()
HEADER = re.compile(rf"({'|'.join(KINDS)})(\([a-z-]+\))?!?: \S.*[^.]")
MOST_CHARACTERS = 50
LONGEST_LINE = 100
MADE_BY_GIT = ("Merge ", "Revert ", "fixup! ", "squash! ")


def problems_in(message):
    lines = [line for line in message.splitlines() if not line.startswith("#")]
    header, body = (lines or [""])[0], lines[1:]
    if header.startswith(MADE_BY_GIT):
        return
    if not HEADER.fullmatch(header):
        yield f"it begins with one of {', '.join(KINDS)}, as in `fix(engine): keep the rows`, and has no final period"
    if len(header) > MOST_CHARACTERS:
        yield f"the subject has {len(header)} characters, more than {MOST_CHARACTERS}"
    if body and body[0]:
        yield "a blank line separates the subject from the body"
    if any(len(line) > LONGEST_LINE and "://" not in line for line in body):
        yield f"a line of the body has more than {LONGEST_LINE} characters"


def messages(arguments):
    if arguments[0] != "--since":
        return [pathlib.Path(arguments[0]).read_text()]
    log = ["git", "log", "--no-merges", "--format=%B%x00", f"{arguments[1]}..HEAD"]
    told = subprocess.run(log, capture_output=True, text=True, check=True).stdout
    return [message.strip("\n") for message in told.split("\0") if message.strip()]


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    found = [(message, list(problems_in(message))) for message in messages(sys.argv[1:])]
    wrong = [(message, problems) for message, problems in found if problems]
    for message, problems in wrong:
        print("\n  ".join([message.splitlines()[0] if message else "(no message)", *problems]))
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
