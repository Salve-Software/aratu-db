"""A message says what kind of change it is, in a subject that fits in one line of a log."""

import unittest

from check_message import problems_in


class CheckMessage(unittest.TestCase):
    def test_a_conventional_message_is_fine(self):
        for message in ("fix(engine): keep the rows", "feat(db)!: name the order\n\nBREAKING CHANGE: it has a name now.", "docs: map the features"):
            self.assertEqual(list(problems_in(message)), [], message)

    def test_what_git_writes_itself_is_fine(self):
        self.assertEqual(list(problems_in("Merge branch 'feat/engine' into develop")), [])

    def test_a_subject_says_its_kind_and_has_no_period(self):
        for message in ("keep the rows", "fixed(engine): keep the rows", "fix(engine) keep the rows", "fix: keep the rows."):
            self.assertEqual(len(list(problems_in(message))), 1, message)

    def test_a_subject_is_short(self):
        self.assertEqual(list(problems_in("fix: " + "a" * 46)), ["the subject has 51 characters, more than 50"])

    def test_a_body_is_apart_and_wrapped(self):
        self.assertEqual(len(list(problems_in("fix: keep the rows\nThey were lost."))), 1)
        self.assertEqual(len(list(problems_in("fix: keep the rows\n\n" + "a" * 101))), 1)

    def test_the_comments_of_git_do_not_count(self):
        self.assertEqual(list(problems_in("fix: keep the rows\n# Please enter the commit message for your changes.")), [])


if __name__ == "__main__":
    unittest.main()
