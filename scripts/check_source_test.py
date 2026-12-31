"""Each rule refuses what it is for, and leaves the rest alone."""

import pathlib
import unittest

import check_source

FILE = pathlib.Path("crates/aratu-db/src/db.rs")


def problems_in(text, path=FILE):
    lines = text.strip("\n").split("\n")
    comments = check_source.check_comments(path, lines, check_source.visibility(lines))
    return [problem for _, problem, _ in [*comments, *check_source.check_lines(path, lines)]]


class CheckSource(unittest.TestCase):
    def test_a_file_of_the_page_is_short_and_so_are_its_lines(self):
        def refused(*lines):
            return [problem for _, problem, _ in check_source.check_page(pathlib.Path("page/grid.js"), lines)]

        self.assertEqual(refused("a" * 130, "// Fine."), [])
        self.assertEqual(refused("a" * 131), ["131 characters, more than 130"])
        self.assertEqual(refused(*[""] * 802), ["801 lines, more than 800"])

    def test_a_public_item_can_have_two_lines_of_documentation(self):
        self.assertEqual(problems_in("/// Opens a file.\n/// Twice is fine.\npub fn open() {}"), [])
        self.assertEqual(problems_in("/// One.\n/// Two.\n/// Three.\npub fn open() {}"), ["doc comment of more than 2 lines"])

    def test_an_example_does_not_count(self):
        self.assertEqual(problems_in("/// Opens a file.\n///\n/// ```\n/// open();\n/// close();\n/// ```\npub fn open() {}"), [])

    def test_a_private_item_has_no_documentation(self):
        self.assertEqual(problems_in("/// Opens a file.\nfn open() {}"), ["doc comment on a private item"])
        self.assertEqual(problems_in("/// Opens a file.\npub(crate) fn open() {}"), ["doc comment on a private item"])

    def test_a_method_of_a_private_type_is_private(self):
        private = "struct Store;\n\nimpl Store {\n    /// Opens a file.\n    pub fn open() {}\n}"
        self.assertEqual(problems_in(private), ["doc comment on a private item"])
        self.assertEqual(problems_in(private.replace("struct", "pub struct")), [])

    def test_a_comment_is_above_a_declaration(self):
        self.assertEqual(problems_in("// SQLite needs this order.\nfn open() {}"), [])
        self.assertEqual(problems_in("fn open() {\n    // Opens it.\n    start();\n}"), ["comment inside the code"])

    def test_a_file_has_few_comments_that_explain_why(self):
        three = "\n\n".join(f"// Because of {number}.\nfn open_{number}() {{}}" for number in range(3))
        self.assertEqual(problems_in(three), ["3 comments that explain why"])

    def test_the_inner_crates_of_aratu_are_not_used(self):
        self.assertEqual(problems_in("use aratu_ui::signal;"), ["use the crate `aratu`"])

    def test_nothing_is_exported_inside_of_a_crate(self):
        self.assertEqual(problems_in("pub(crate) use select::Select;"), ["export inside a crate"])


if __name__ == "__main__":
    unittest.main()
