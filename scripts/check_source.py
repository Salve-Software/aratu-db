#!/usr/bin/env python3
"""Refuses what docs/contributing/structure.md and comments.md do not allow and clippy cannot see."""

import pathlib
import re
import subprocess
import sys

MOST_LINES = 800
MOST_DOC_LINES = 2
LINES_PER_WHY = 100

DECLARES = re.compile(
    r"(pub(\([^)]*\))? )?(default |const |async |unsafe |extern \"[^\"]*\" )*"
    r"(fn|struct|enum|union|trait|type|const|static|mod|impl|use|macro_rules!|extern)\b"
)
TYPE = re.compile(r"\s*(pub(\([^)]*\))? )?(struct|enum|union|trait) (\w+)")
IMPL = re.compile(r"(unsafe )?impl(<.*?>)? (.* for )?&?(\w+::)*(?P<type>\w+)")
# Aratu can change these in any version. One file has all of them, for them to be replaced at once.
HIDDEN = re.compile(r"\baratu::(is_taped|is_played|fact_of_now|is_opening|has_slow_disk|set_slow_disk|code_version)\b")
PLACE_OF_HIDDEN = "crates/aratu-db-engine/src/runtime.rs"
INNER_CRATE = re.compile(r"\baratu_(ui|system|reactive|scene|shell|render)\b")


def sources():
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "*.rs"], capture_output=True, text=True, check=True)
    return [path for path in map(pathlib.Path, listed.stdout.splitlines()) if path.exists()]


def crate_of(path):
    parts = path.parts
    return "/".join(parts[: parts.index("src")]) if "src" in parts else str(path.parent)


def visibility(lines):
    """The visibility with which each type of a file is declared."""
    return {found[4]: found[1] or "" for found in map(TYPE.match, lines) if found}


def prose_lines(doc):
    """The number of lines of a doc comment before its example."""
    text = [line.strip().removeprefix("///").strip() for line in doc]
    example = next((at for at, line in enumerate(text) if line.startswith("```")), len(text))
    return sum(1 for line in text[:example] if line)


def after_attributes(lines, at):
    """The first line after the attributes that begin at a line, however many lines each has."""
    while at < len(lines) and lines[at].strip().startswith(("#[", "#![")):
        while not lines[at].rstrip().endswith("]"):
            at += 1
        at += 1
    return at


class Owner:
    """What the lines of an item are part of: a public type, a private one, a trait or an enum."""

    def __init__(self, types):
        self.types, self.kind = types, None

    def read(self, line, code):
        block = IMPL.match(line)
        if block:
            is_private = self.types.get(block["type"], "pub ") != "pub " or block[3]
            self.kind = "private" if is_private else "public"
        elif re.match(r"pub (unsafe )?trait \w+", line):
            self.kind = "trait"
        elif re.match(r"pub enum \w+", line):
            self.kind = "enum"
        elif not code.startswith(("//", "#", "}", ")")):
            self.kind = None

    def shows(self, declared, attributes, is_inside):
        if declared.startswith("macro_rules!"):
            return any("macro_export" in line for line in attributes)
        if not is_inside:
            return declared.startswith("pub ")
        if self.kind == "trait":
            return DECLARES.match(declared) is not None
        return self.kind == "enum" or declared.startswith("pub ") and self.kind != "private"


def check_comments(path, lines, types):
    owner, whys, at = Owner(types), 0, 0
    while at < len(lines):
        line = lines[at]
        code = line.strip()
        if line and not line[0].isspace():
            owner.read(line, code)
        if not code.startswith("//") or code.startswith("//!"):
            at += 1
            continue
        start, mark = at, "///" if code.startswith("///") else "//"
        while at < len(lines) and lines[at].strip().startswith(mark):
            at += 1
        after = after_attributes(lines, at)
        declared = lines[after].strip() if after < len(lines) else ""
        where = f"{path}:{start + 1}"
        if mark == "///":
            if not owner.shows(declared, lines[at:after], line[0].isspace()):
                yield where, "doc comment on a private item", declared
            elif prose_lines(lines[start:at]) > MOST_DOC_LINES and not declared.startswith("pub trait"):
                yield where, f"doc comment of more than {MOST_DOC_LINES} lines", declared
        else:
            whys += 1
            if not DECLARES.match(declared):
                yield where, "comment inside the code", code
    if whys > max(2, len(lines) // LINES_PER_WHY):
        yield str(path), f"{whys} comments that explain why", "say it with names, a test or an ADR"


def check_lines(path, lines):
    for number, line in enumerate(lines, 1):
        where = f"{path}:{number}"
        if re.match(r"\s*pub\(in ", line):
            yield where, "pub(in path)", line.strip()
        if re.match(r"pub\((crate|super)\) use ", line):
            yield where, "export inside a crate", line.strip()
        if INNER_CRATE.search(line):
            yield where, "use the crate `aratu`", line.strip()
        if HIDDEN.search(line) and str(path) != PLACE_OF_HIDDEN and "/tests/" not in str(path):
            yield where, f"a hidden function belongs in {PLACE_OF_HIDDEN}", line.strip()


def problems():
    texts = {path: path.read_text().split("\n") for path in sources()}
    types = {}
    for path, lines in texts.items():
        types.setdefault(crate_of(path), {}).update(visibility(lines))
    for path, lines in texts.items():
        if len(lines) > MOST_LINES + 1:
            yield str(path), f"{len(lines) - 1} lines, more than {MOST_LINES}", "split it by subject"
        yield from check_comments(path, lines, {**types[crate_of(path)], **visibility(lines)})
        yield from check_lines(path, lines)


def main():
    found = list(problems())
    for where, problem, what in found:
        print(f"{where}: {problem}: {what}")
    if found:
        sys.exit(f"{len(found)} problems, by docs/contributing/structure.md and docs/contributing/comments.md")


if __name__ == "__main__":
    main()
