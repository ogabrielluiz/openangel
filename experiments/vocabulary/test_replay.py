import os
import unittest
from unittest.mock import Mock

import readers
import sdk_check


class Replay(unittest.TestCase):
    def test_plan_starts_with_the_bench_even_if_another_answer_comes_first(self):
        cases = list(reversed(sdk_check.CASES))
        groups = sdk_check.plan(cases)
        for indexes in groups.values():
            self.assertEqual(cases[indexes[0]]["paragraph"], "Quero um banco na sombra.")
        self.assertEqual(sorted(map(len, groups.values())), [3, 3, 9, 22])

    def test_a_cached_view_cannot_mask_a_second_revocation(self):
        forum = Mock(return_value="revoked")
        with self.assertRaisesRegex(AssertionError, "Forum"):
            sdk_check.check_survivor(forum, {}, 0, 2)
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
