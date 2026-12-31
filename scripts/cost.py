#!/usr/bin/env python3
"""What a branch costs, in instructions of the processor, against the commit that it began from.

    python3 -B scripts/cost.py <commit> [<word>]    the working copy, against where it left this commit
    python3 -B scripts/cost.py --twice [<word>]     one program two times, which shows how much is noise

With a word, only the cases that have it in their name are counted. It fails if one of them costs 3% more or all of them together
1%, unless a commit of the branch says why in its body:

    Costs: a page is read by its key

A Mac counts the instructions itself. On Linux Valgrind does, which has to be installed.
"""

import argparse
import pathlib
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
from collections import namedtuple

ROOT = pathlib.Path(__file__).resolve().parent.parent
PLACE = ROOT / "target/cost"
# Both programs are built here, one after the other, so that cargo only builds again what differs.
TREE = PLACE / "tree"
PROGRAM = "aratu-db-bench"
LIMIT_OF_A_CASE = 3.0
LIMIT_OF_ALL = 1.0
# Some runs of the same program do a little more, once. So a case that seems to have changed by more than this is counted again.
DOUBTFUL = 1.0
TIMES_TO_DOUBT = 3
RUNS_TO_PREPARE = 5
IS_MAC = sys.platform == "darwin"
# A Mac also counts what the system does for the program, which differs each time. Valgrind counts the program alone.
RUNS = 3 if IS_MAC else 1
FEWER_ROUNDS = 1 if IS_MAC else 20
WHY = re.compile(r"^Costs: *(\S.*)$", re.M)


class Row(namedtuple("Row", "name before now")):
    @property
    def change(self):
        return 100 * (self.now / self.before - 1) if self.before else None

    def __str__(self):
        before = f"{self.before:,.0f}" if self.before else ""
        change = "new" if self.change is None else f"{self.change:+.1f}%"
        return f"| {self.name} | {before} | {self.now:,.0f} | {change} |"


def run(*command, cwd=ROOT, **options):
    return subprocess.run(list(map(str, command)), cwd=cwd, check=True, text=True, **options)


def output(*command, cwd=ROOT):
    return run(*command, cwd=cwd, stdout=subprocess.PIPE).stdout.strip()


def files_in(tree, *parts):
    listed = output("git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", *parts, cwd=tree)
    return {name for name in listed.split("\0") if name and (tree / name).is_file()}


def check_out(commit):
    if not (TREE / ".git").exists():
        run("git", "worktree", "prune")
        run("git", "worktree", "add", "--quiet", "--force", "--detach", TREE, commit)
    run("git", "checkout", "--quiet", "--force", "--detach", commit, cwd=TREE)
    run("git", "clean", "--quiet", "--force", "-d", cwd=TREE)


def copy_what_is_here(*parts):
    here = files_in(ROOT, *parts)
    for name in files_in(TREE, *parts) - here:
        (TREE / name).unlink()
    for name in here:
        source, target = ROOT / name, TREE / name
        if not target.exists() or source.read_bytes() != target.read_bytes():
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)


def build(name):
    run("cargo", "build", "--quiet", "--release", "--package", PROGRAM, "--target-dir", PLACE / "build", cwd=TREE)
    return shutil.copy2(PLACE / "build/release" / PROGRAM, PLACE / name)


def program_before(commit):
    """The cases as they are now, with the library of the commit. If they do not fit together, those of the commit."""
    check_out(commit)
    if not (TREE / "bench/src/cases.rs").exists():
        return None
    copy_what_is_here("bench")
    try:
        return build("before")
    except subprocess.CalledProcessError:
        check_out(commit)
        return build("before")


def program_now():
    copy_what_is_here()
    return build("now")


def instructions(program, case, rounds):
    if IS_MAC:
        told = run("/usr/bin/time", "-l", program, case, rounds, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE).stderr
        return int(re.search(r"(\d+) +instructions retired", told)[1])
    with tempfile.NamedTemporaryFile() as counts:
        callgrind = ["valgrind", "--quiet", "--tool=callgrind", f"--callgrind-out-file={counts.name}"]
        run(*callgrind, program, case, rounds, stdout=subprocess.DEVNULL)
        return int(re.search(r"^totals: (\d+)", pathlib.Path(counts.name).read_text(errors="replace"), re.M)[1])


def cases_of(program, word):
    listed = (line.split("\t") for line in output(program, "cases").splitlines())
    return {name: max(int(rounds) // FEWER_ROUNDS, 1) for name, rounds in listed if word in name}


def counted(program, cases):
    """The instructions of one round of each case, without those that prepare it."""
    if not cases:
        return {}
    least = lambda case, rounds, runs: min(instructions(program, case, rounds) for _ in range(runs))
    prepare = least(next(iter(cases)), 0, RUNS_TO_PREPARE)
    return {case: (least(case, rounds, RUNS) - prepare) / rounds for case, rounds in cases.items()}


def compared(before, now, word):
    """The rows of the table. What seems to have changed is counted again, and the least of all times is what it takes."""
    known = cases_of(before, word) if before else {}
    cases = cases_of(now, word)
    was, found = counted(before, known), counted(now, cases)
    for _ in range(TIMES_TO_DOUBT):
        doubtful = {name: cases[name] for name in found if name in was and abs(found[name] / was[name] - 1) > DOUBTFUL / 100}
        for counts, program in ((was, before), (found, now)):
            counts |= {name: min(counts[name], count) for name, count in counted(program, doubtful).items()}
    return [Row(name, was.get(name), count) for name, count in found.items()]


def judge(rows, why):
    """Prints the table, and returns the exit code."""
    print("## What it costs\n\n| Instructions of | Before | Now | |\n| --- | ---: | ---: | ---: |")
    print("\n".join(map(str, sorted(rows, key=lambda row: -abs(row.change or 0)))))
    known = [row for row in rows if row.before]
    if not known:
        return 0
    mean = 100 * (statistics.geometric_mean(row.now / row.before for row in known) - 1)
    print(f"\nAll of them together: {mean:+.1f}%.")
    dearer = [row.name for row in known if row.change > LIMIT_OF_A_CASE]
    if len(known) > 2 and mean > LIMIT_OF_ALL:
        dearer.append("all of them together")
    if not dearer:
        return 0
    print(f"\nPast the limits, which are {LIMIT_OF_A_CASE:g}% for one and {LIMIT_OF_ALL:g}% for all: {', '.join(dearer)}.")
    if why:
        print("The commits say why: " + "; ".join(why) + ".")
        return 0
    print("If it has to be so, a commit says why in its body: `Costs: …`")
    return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--twice", action="store_true")
    parser.add_argument("words", nargs="*")
    asked = parser.parse_args()
    PLACE.mkdir(parents=True, exist_ok=True)
    if asked.twice:
        check_out("HEAD")
        now = program_now()
        before, word, why = now, "".join(asked.words[:1]), []
    else:
        if not asked.words:
            parser.error("against which commit?")
        base = output("git", "merge-base", "HEAD", asked.words[0])
        word, why = "".join(asked.words[1:2]), WHY.findall(output("git", "log", "--format=%B", f"{base}..HEAD"))
        before, now = program_before(base), program_now()
    return judge(compared(before, now, word), why)


if __name__ == "__main__":
    sys.exit(main())
