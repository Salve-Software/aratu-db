"""A cost that grows past the limits fails, unless a commit says why."""

import contextlib
import io
import unittest

from cost import Row, judge


def judged(rows, why=()):
    told = io.StringIO()
    with contextlib.redirect_stdout(told):
        code = judge(rows, list(why))
    return code, told.getvalue()


class Cost(unittest.TestCase):
    def test_less_than_the_limit_is_fine(self):
        self.assertEqual(judged([Row("read", 1_000, 1_029), Row("write", 1_000, 980)])[0], 0)

    def test_one_case_past_its_limit_fails(self):
        code, told = judged([Row("read", 1_000, 1_031), Row("write", 1_000, 1_000)])
        self.assertEqual(code, 1)
        self.assertIn("read", told.split("Past the limits")[1])

    def test_all_cases_together_have_a_limit_of_their_own(self):
        rows = [Row(name, 1_000, 1_015) for name in ("read", "write", "open")]
        self.assertEqual(judged(rows)[0], 1)

    def test_a_reason_in_a_commit_is_enough(self):
        code, told = judged([Row("read", 1_000, 2_000)], ["a row is checked"])
        self.assertEqual(code, 0)
        self.assertIn("a row is checked", told)

    def test_a_new_case_is_shown_and_not_judged(self):
        code, told = judged([Row("read", None, 1_000)])
        self.assertEqual(code, 0)
        self.assertIn("new", told)


if __name__ == "__main__":
    unittest.main()
