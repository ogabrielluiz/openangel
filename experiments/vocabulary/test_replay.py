import os
import unittest
from datetime import datetime
from unittest.mock import Mock

import readers
import sdk_check


class Replay(unittest.TestCase):
    def test_the_deadline_is_measured_from_the_issuing_read(self):
        read = {"kind": "read", "permission": "b", "version": 4, "at": "2026-10-01T00:00:00.123Z"}
        resumed = {**read, "at": "2026-10-01T00:00:06.000Z"}
        for seconds in (4, 6):
            deadline = datetime.fromisoformat(f"2026-10-01T00:00:0{seconds}.123Z")
            with self.subTest(seconds=seconds), self.assertRaisesRegex(AssertionError, "deadline"):
                sdk_check.check_deadlines([read, resumed], {("b", 4): deadline})
        valid = datetime.fromisoformat("2026-10-01T00:00:05.123Z")
        sdk_check.check_deadlines([read, resumed], {("b", 4): valid})

    def test_plan_starts_with_the_bench_even_if_another_answer_comes_first(self):
        scenarios = sdk_check.plan(reversed(list(sdk_check.rows())))
        for run in scenarios:
            self.assertEqual(run.answers[0].text, "Quero um banco na sombra.")
            self.assertTrue(all(run.answers[0].local.values()))
        self.assertEqual(sorted((run.stop, len(run.answers)) for run in scenarios),
                         [(5, 1), (30, 3), (30, 3), (30, 9), (30, 22)])

    def test_a_cached_view_cannot_mask_a_second_revocation(self):
        forum = Mock(return_value="revoked")
        with self.assertRaisesRegex(AssertionError, "Forum"):
            sdk_check.check_survivor(forum, None, 2)
        forum.assert_called_once_with("sync")

    def test_a_read_before_either_revocation_does_not_prove_independence(self):
        grants = {"orchard": "a", "forum": "b"}
        read = {"kind": "read", "permission": "b", "version": 3}
        first, second = ({"kind": "revoked", "permission": p} for p in ("a", "b"))
        with self.assertRaisesRegex(AssertionError, "between"):
            sdk_check.check_revocations([read, first, second], grants, 3)
        sdk_check.check_revocations([first, read, second], grants, 3)

    def test_partial_reply_cannot_hold_the_reader_open(self):
        read, write = os.pipe()
        try:
            os.write(write, b'"rea')
            with self.assertRaises(TimeoutError):
                readers.read_reply(read, timeout=0.05)
        finally:
            os.close(write)
            os.close(read)

    def test_eof_is_not_a_complete_reply(self):
        read, write = os.pipe()
        os.write(write, b'"ready"')
        os.close(write)
        try:
            with self.assertRaisesRegex(RuntimeError, "closed"):
                readers.read_reply(read)
        finally:
            os.close(read)
