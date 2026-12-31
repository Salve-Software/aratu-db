"""What is wrong in the documentation is found, and what is right is not."""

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

    def test_code_of_an_example_may_leave_lines_out(self):
        code = "fn add() {\n    begin();\n    write();\n    end();\n}\n"
        self.assertTrue(check_docs.is_in(code, "    begin();\n    write();\n"))
        self.assertTrue(check_docs.is_in(code, "fn add() {\n    // …\n    end();\n}\n"))
        self.assertFalse(check_docs.is_in(code, "fn add() {\n    end();\n"))
        self.assertFalse(check_docs.is_in(code, "    end();\n    // …\n    begin();\n"))
        self.assertFalse(check_docs.is_in(code, "begin();\n"))

    def test_code_that_no_example_has_is_found(self):
        self.page.write_text("# A page\n\n```rust\nadd();\n```\n\n```rust\nremove();\n```\n\n```sh\nls\n```\n")
        self.assertEqual(list(check_docs.invented_code(self.page, ["start();\n", "add();\nend();\n"])), [7])


if __name__ == "__main__":
    unittest.main()
