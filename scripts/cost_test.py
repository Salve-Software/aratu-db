"""A cost that grows past the limits fails, unless a commit says why."""

import contextlib
import io
import unittest
from unittest import mock

import cost
from cost import Row, judge


def judged(rows, why=()):
    told = io.StringIO()
    with contextlib.redirect_stdout(told):
        code = judge(rows, list(why))
    return code, told.getvalue()


class Program:
    """Takes 10,000 instructions for a round, and in one of its runs some more for what is done once."""

    def __init__(self, run_with_more=None):
        self.run_with_more, self.runs = run_with_more, 0

    def instructions(self, rounds):
        self.runs += 1
        return 5_000_000 + 10_000 * rounds + 292_000 * (self.runs == self.run_with_more)


def changes(before, now):
    by_program = lambda program, _, rounds: program.instructions(rounds)
    cases = lambda *_: {"open": 10, "read": 2_000}
    with mock.patch.multiple(cost, IS_MAC=False, RUNS=1, instructions=by_program, cases_of=cases):
        return [round(row.change, 3) for row in cost.compared(before, now, "")]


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

    def test_what_only_one_run_does_is_not_a_cost(self):
        for run in range(1, 8):
            with self.subTest(run=run):
                self.assertEqual(changes(Program(), Program(run)), [0, 0])
                self.assertEqual(changes(Program(run), Program()), [0, 0])


if __name__ == "__main__":
    unittest.main()
