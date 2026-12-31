#!/usr/bin/env python3
"""Refuses links in the documentation that lead nowhere, lines that are too long to read beside code, and code in the guide that is
in no example."""

import pathlib
import re
import subprocess
import sys

LONGEST_LINE = 130
LINK = re.compile(r"\]\(([^)\s]+)\)")
HEADING = re.compile(r"^#+ (.+)$", re.M)
GUIDE = pathlib.Path("docs/GUIDE.md")
RUST = re.compile(r"^```rust\n(.*?)^```$", re.M | re.S)
LEFT_OUT = re.compile(r"^ *// …\n", re.M)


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


def is_in(code, block):
    """Whether the code has the lines of the block, of which `// …` leaves some out."""
    start = 0
    for part in LEFT_OUT.split(block):
        found = f"\n{code}".find(f"\n{part}", start)
        if found < 0:
            return False
        start = found + len(part)
    return True


def invented_code(page, examples):
    """The line of each block of Rust that no example has."""
    text = page.read_text()
    for block in RUST.finditer(text):
        if not any(is_in(code, block[1]) for code in examples):
            yield text.count("\n", 0, block.start()) + 1


def problems():
    examples = [path.read_text() for path in pathlib.Path("examples").glob("*/src/**/*.rs")]
    for line in invented_code(GUIDE, examples):
        yield f"{GUIDE}:{line}: no example has this code"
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
