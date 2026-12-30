#!/usr/bin/env python3
"""Refuses links in the documentation that lead nowhere, and lines that are too long to read beside code."""

import pathlib
import re
import subprocess
import sys

LONGEST_LINE = 130
LINK = re.compile(r"\]\(([^)\s]+)\)")
HEADING = re.compile(r"^#+ (.+)$", re.M)


def documents():
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "*.md"], capture_output=True, text=True, check=True)
    return [path for path in map(pathlib.Path, listed.stdout.splitlines()) if path.exists()]


def anchors(path):
    """The anchors that GitHub makes of the headings of a file."""
    words = (re.sub(r"[^\w\- ]", "", heading.lower()) for heading in HEADING.findall(path.read_text()))
    return {heading.replace(" ", "-") for heading in words}


def problem_of(path, link):
    if re.match(r"[a-z]+:", link):
        return None
    file, _, anchor = link.partition("#")
    target = path.parent / file if file else path
    if not target.exists():
        return "there is no such file"
    if anchor and target.suffix == ".md" and anchor not in anchors(target):
        return "there is no such heading"
    return None


def problems():
    for path in documents():
        is_code = False
        for number, line in enumerate(path.read_text().splitlines(), 1):
            if line.startswith("```"):
                is_code = not is_code
            if len(line) > LONGEST_LINE and not is_code and not line.startswith("|"):
                yield f"{path}:{number}: {len(line)} characters, more than {LONGEST_LINE}"
            for link in LINK.findall("" if is_code else line):
                problem = problem_of(path, link)
                if problem:
                    yield f"{path}:{number}: {link}: {problem}"


def main():
    found = list(problems())
    print("\n".join(found), end="\n" if found else "")
    if found:
        sys.exit(f"{len(found)} problems in the documentation")


if __name__ == "__main__":
    main()
