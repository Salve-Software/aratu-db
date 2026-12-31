#!/usr/bin/env python3
"""The next version of aratu-db, by what the commits since the last one say of themselves.

    python3 -B scripts/release.py next [--beta]    tells it, and why. Nothing if an app would see no change
    python3 -B scripts/release.py branch [<name>]  tells the name of its branch, or fails if this is not the name
    python3 -B scripts/release.py notes <version>  tells what is new in it, for its page
    python3 -B scripts/release.py set <version>    writes it into Cargo.toml and Cargo.lock

docs/contributing/releases.md tells how a version is made.
"""

import argparse
import pathlib
import re
import subprocess
import sys
from collections import namedtuple

REPOSITORY = "https://github.com/Salve-Software/aratu-db"
# A branch has no number. Only the commit of a tag has the one of its version.
BETWEEN_VERSIONS = "0.0.0-dev"
FIRST = "0.1.0"
FOR_APPS = {"feat": "New", "perf": "Faster", "fix": "Corrected", "revert": "Taken back"}

HEADER = re.compile(r"(?P<kind>[a-z]+)(\((?P<part>[^)]+)\))?(?P<breaks>!)?: (?P<subject>\S.*)")
BREAKS = re.compile(r"^BREAKING[ -]CHANGE: (.+(\n(?![\w-]+: ).+)*)", re.M)
NUMBER = re.compile(r"v?(\d+)\.(\d+)\.(\d+)(-beta\.(\d+))?")
ARATU = re.compile(r'^aratu = \{ git = "[^"]+", (?P<at>\w+ = "[^"]+")', re.M)

Commit = namedtuple("Commit", "id kind part subject breaks")


class Version(namedtuple("Version", "major minor patch beta")):
    """`0.2.0`, or `0.2.0-beta.3`, which comes before it."""

    @classmethod
    def read(cls, text):
        found = NUMBER.fullmatch(text)
        if not found:
            raise argparse.ArgumentTypeError(f"{text} is not like 0.2.0 or 0.2.0-beta.1")
        return cls(*(int(found[at]) if found[at] else None for at in (1, 2, 3, 5)))

    @property
    def order(self):
        return (self.major, self.minor, self.patch, self.beta is None, self.beta or 0)

    @property
    def stable(self):
        return self._replace(beta=None)

    # The commit of a tag has the number, and is in no branch. It was made of this one.
    @property
    def made_of(self):
        return f"v{self}^{{commit}}^"

    def __str__(self):
        beta = "" if self.beta is None else f"-beta.{self.beta}"
        return f"{self.major}.{self.minor}.{self.patch}{beta}"


def git(*arguments):
    return subprocess.run(["git", *arguments], capture_output=True, text=True, check=True).stdout


def versions():
    return sorted((Version.read(tag) for tag in git("tag", "--list", "v*").split() if NUMBER.fullmatch(tag)), key=lambda version: version.order)


def last_stable():
    return next((version for version in reversed(versions()) if version.beta is None), None)


def commit_of(told):
    name, header, body = told.strip("\n").split("\0")
    said, why = HEADER.fullmatch(header), BREAKS.search(body)
    if not said:
        return Commit(name, None, None, header, None)
    breaks = why[1].strip() if why else "" if said["breaks"] else None
    return Commit(name, said["kind"], said["part"], said["subject"], breaks)


def changes_since(version):
    """Those that an app can notice, the last one first."""
    told = git("log", "--no-merges", "--format=%h%x00%s%x00%b%x01", f"{version.made_of}..HEAD" if version else "HEAD")
    commits = (commit_of(one) for one in told.split("\x01") if one.strip())
    return [commit for commit in commits if commit.kind in FOR_APPS or commit.breaks is not None]


def after(version, changes):
    """Raises the number that cargo looks at: it takes any `0.1.x` for `0.1.0`, and no `0.2.0`."""
    breaks = any(commit.breaks is not None for commit in changes)
    major, minor, patch, _ = version
    if breaks:
        return Version(major + 1, 0, 0, None) if major else Version(0, minor + 1, 0, None)
    if major and any(commit.kind == "feat" for commit in changes):
        return Version(major, minor + 1, 0, None)
    return Version(major, minor, patch + 1, None)


def aratu():
    """How Cargo.toml names Aratu, as in `tag = "v0.1.2"`."""
    return ARATU.search(pathlib.Path("Cargo.toml").read_text())["at"]


def next_version(is_beta=False):
    if not aratu().startswith("tag "):
        return None, f"Aratu is named by `{aratu()}`, and an app would have to write the same"
    stable = last_stable()
    changes = changes_since(stable)
    if not changes:
        return None, f"nothing for apps since {stable or 'the beginning'}"
    coming = after(stable, changes) if stable else Version.read(FIRST)
    counts = ((title, sum(commit.kind == kind for commit in changes)) for kind, title in FOR_APPS.items())
    why = f"after {stable or 'nothing'}: " + ", ".join(f"{title.lower()} {count}" for title, count in counts if count)
    if not is_beta:
        return coming, why
    betas = [version for version in versions() if version.beta is not None and version.stable == coming]
    if betas and not changes_since(betas[-1]):
        return None, f"nothing for apps since {betas[-1]}"
    return coming._replace(beta=betas[-1].beta + 1 if betas else 1), why


def branch(name=None):
    version, why = next_version()
    if not version:
        sys.exit(f"There is no version to bring out: {why}.")
    needed = f"release/v{version}"
    if name and name != needed:
        sys.exit(f"This is {name}, and what is in it makes {version}. Go on in {needed}, made from this one.")
    return needed


def news(version):
    earlier = [other for other in versions() if other.order < version.order and (version.beta is not None or other.beta is None)]
    if not earlier:
        return f"The first version. The [README]({REPOSITORY}/blob/v{version}/README.md) tells what it does, and what is planned."
    changes = changes_since(earlier[-1])
    line = lambda commit: "- " + (f"**{commit.part}**: " if commit.part else "") + f"{commit.subject} ({commit.id})"
    breaking = [commit for commit in changes if commit.breaks is not None]
    parts = []
    if breaking:
        told = (line(commit) + "".join(f"\n  {part}" for part in commit.breaks.splitlines()) for commit in breaking)
        parts.append("## What an app has to change\n\n" + "\n".join(told))
    for kind, title in FOR_APPS.items():
        lines = [line(commit) for commit in changes if commit.kind == kind and commit.breaks is None]
        if lines:
            parts.append(f"## {title}\n\n" + "\n".join(lines))
    return "\n\n".join(parts)


def notes(version):
    how = (
        f'## To use it\n\n```toml\naratu-db = {{ git = "{REPOSITORY}", tag = "v{version}" }}\n```\n\n'
        f"An app has to take Aratu with the same words, or Cargo builds two of them: `{aratu()}`."
    )
    beta = "" if version.beta is None else f"This is a beta: what is new may still change before {version.stable}.\n\n"
    return f"{beta}{news(version)}\n\n{how}\n"


def set_version(version):
    for name in ("Cargo.toml", "Cargo.lock"):
        file = pathlib.Path(name)
        text, own = file.read_text(), f'version = "{BETWEEN_VERSIONS}"'
        if own not in text:
            sys.exit(f"{name} does not have {own}")
        file.write_text(text.replace(own, f'version = "{version}"'))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("next").add_argument("--beta", action="store_true")
    commands.add_parser("branch").add_argument("name", nargs="?")
    for name in ("notes", "set"):
        commands.add_parser(name).add_argument("version", type=Version.read)
    asked = parser.parse_args()
    if asked.command == "next":
        version, why = next_version(asked.beta)
        print(why, file=sys.stderr)
        print(version or "")
    elif asked.command == "branch":
        print(branch(asked.name))
    elif asked.command == "notes":
        print(notes(asked.version), end="")
    else:
        set_version(asked.version)


if __name__ == "__main__":
    main()
