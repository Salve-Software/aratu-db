"""Versions are made in a repository that exists for one test."""

import os
import pathlib
import subprocess
import tempfile
import unittest
from unittest import mock

import release
from release import Version

SETTINGS = ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"]
MANIFEST = '[workspace.package]\nversion = "0.0.0-dev"\n\n[workspace.dependencies]\naratu = { git = "https://example.com/aratu", tag = "v0.1.2" }\n'


def git(*arguments):
    subprocess.run(["git", *SETTINGS, *arguments], check=True, capture_output=True)


def commit(message):
    git("commit", "--allow-empty", "--message", message)


def bring_out(version):
    """Tags a commit that is in no branch, as the workflow does."""
    release.set_version(Version.read(version))
    git("commit", "--all", "--message", f"release: {version}")
    git("tag", "--annotate", f"v{version}", "--message", version)
    git("reset", "--hard", "HEAD^")


def leave_the_repository_of_the_hook():
    """In a linked worktree git tells its hooks where the repository is, and all that they start would work on it."""
    told = subprocess.run(["git", "rev-parse", "--local-env-vars"], check=True, capture_output=True, text=True)
    for name in told.stdout.split():
        os.environ.pop(name, None)


class Release(unittest.TestCase):
    def setUp(self):
        folder, before = tempfile.TemporaryDirectory(), os.getcwd()
        self.addCleanup(folder.cleanup)
        self.addCleanup(os.chdir, before)
        os.chdir(folder.name)
        environment = mock.patch.dict(os.environ)
        environment.start()
        self.addCleanup(environment.stop)
        leave_the_repository_of_the_hook()
        git("init")
        pathlib.Path("Cargo.toml").write_text(MANIFEST)
        pathlib.Path("Cargo.lock").write_text('[[package]]\nname = "aratu-db"\nversion = "0.0.0-dev"\n')
        git("add", "Cargo.toml", "Cargo.lock")
        commit("feat(db): select rows")

    def next(self, is_beta=False):
        return str(release.next_version(is_beta)[0])

    def test_the_first_version_has_a_number_of_its_own(self):
        self.assertEqual(self.next(), "0.1.0")

    def test_a_correction_raises_the_last_number(self):
        bring_out("0.1.0")
        commit("fix(db): keep the rows")
        self.assertEqual(self.next(), "0.1.1")

    def test_a_change_that_breaks_apps_raises_the_one_before(self):
        bring_out("0.1.0")
        commit("feat(db)!: name the order")
        self.assertEqual(self.next(), "0.2.0")
        self.assertEqual(str(release.after(Version.read("1.2.3"), release.changes_since(release.last_stable()))), "2.0.0")

    def test_what_no_app_sees_makes_no_version(self):
        bring_out("0.1.0")
        commit("docs: describe the crates")
        self.assertEqual(self.next(), "None")

    def test_a_test_never_works_on_the_repository_of_a_hook(self):
        with tempfile.TemporaryDirectory() as other:
            git("init", other)
            before = sorted(pathlib.Path(other).rglob("*"))
            with mock.patch.dict(os.environ, {"GIT_DIR": f"{other}/.git", "GIT_INDEX_FILE": f"{other}/.git/index"}):
                inner = Release("test_the_first_version_has_a_number_of_its_own")
                self.assertTrue(inner.run().wasSuccessful())
            self.assertEqual(sorted(pathlib.Path(other).rglob("*")), before)

    def test_a_beta_counts_up_until_the_version_is_out(self):
        self.assertEqual(self.next(is_beta=True), "0.1.0-beta.1")
        bring_out("0.1.0-beta.1")
        self.assertEqual(self.next(is_beta=True), "None")
        commit("fix(db): keep the rows")
        self.assertEqual(self.next(is_beta=True), "0.1.0-beta.2")

    def test_nothing_comes_out_while_a_commit_of_aratu_is_named(self):
        pathlib.Path("Cargo.toml").write_text(MANIFEST.replace('tag = "v0.1.2"', 'rev = "4a38121c"'))
        self.assertEqual(self.next(), "None")
        self.assertEqual(self.next(is_beta=True), "None")
        with self.assertRaises(SystemExit):
            release.branch()

    def test_a_branch_has_the_name_of_its_version(self):
        self.assertEqual(release.branch(), "release/v0.1.0")
        with self.assertRaises(SystemExit):
            release.branch("release/v0.2.0")

    def test_the_page_says_what_to_change_and_which_aratu_to_take(self):
        bring_out("0.1.0")
        commit("feat(db)!: name the order\n\nBREAKING CHANGE: `sort` is `order_by` now.")
        commit("fix(engine): keep the rows")
        page = release.notes(Version.read("0.2.0"))
        self.assertIn("## What an app has to change\n\n- **db**: name the order", page)
        self.assertIn("`sort` is `order_by` now.", page)
        self.assertIn("## Corrected\n\n- **engine**: keep the rows", page)
        self.assertIn('`tag = "v0.1.2"`', page)
        self.assertNotIn("select rows", page)

    def test_the_page_of_the_first_version_leads_to_the_readme(self):
        for version in ("0.1.0-beta.1", "0.1.0"):
            page = release.notes(Version.read(version))
            self.assertIn(f"/blob/v{version}/README.md", page)
            self.assertNotIn("select rows", page)
        bring_out("0.1.0-beta.1")
        commit("fix(engine): keep the rows")
        self.assertIn("keep the rows", release.notes(Version.read("0.1.0-beta.2")))
        self.assertNotIn("keep the rows", release.notes(Version.read("0.1.0")))


if __name__ == "__main__":
    unittest.main()
