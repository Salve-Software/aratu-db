"""A link that leads nowhere is found, and one that leads somewhere is not."""

import pathlib
import tempfile
import unittest

import check_docs


class CheckDocs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.page = pathlib.Path(folder.name) / "page.md"
        self.page.write_text("# A page\n\n## How to write one\n\n## `live_with`, and more\n")

    def test_a_link_leads_to_a_file(self):
        self.assertIsNone(check_docs.problem_of(self.page, "page.md"))
        self.assertEqual(check_docs.problem_of(self.page, "other.md"), "there is no such file")

    def test_a_link_leads_to_a_heading(self):
        self.assertIsNone(check_docs.problem_of(self.page, "#how-to-write-one"))
        self.assertIsNone(check_docs.problem_of(self.page, "page.md#live_with-and-more"))
        self.assertEqual(check_docs.problem_of(self.page, "#how-to-read-one"), "there is no such heading")

    def test_a_link_to_another_site_is_left_alone(self):
        self.assertIsNone(check_docs.problem_of(self.page, "https://www.sqlite.org/wal.html#nothing"))


if __name__ == "__main__":
    unittest.main()
