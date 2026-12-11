import unittest
from unittest.mock import patch

from personal_check import (
    APPROVED, TERMS, FixtureError, InvalidReply, before, check_limit, check_permission, wire_time,
)


class PermissionReplyTest(unittest.TestCase):
    def setUp(self):
        self.deadline = "2026-01-01T12:00:06Z"
        self.ask_by = wire_time(self.deadline, "askBy")
        self.reply = {
            "status": "expired",
            "question": TERMS["question"],
            "purpose": TERMS["purpose"],
            "askBy": self.deadline,
            "answer": None,
        }

    def test_expired_with_explicit_null(self):
        check_permission(self.reply, "expired", self.ask_by)

    def test_expired_with_text_fails(self):
        self.reply["answer"] = {"text": APPROVED, "version": 1, "useBy": self.deadline}
        with self.assertRaisesRegex(InvalidReply, "must have answer set to null"):
            check_permission(self.reply, "expired", self.ask_by)

    def test_missing_answer_fails_for_each_status(self):
        del self.reply["answer"]
        for status in ("active", "expired", "revoked"):
            with self.subTest(status=status):
                self.reply["status"] = status
                with self.assertRaisesRegex(InvalidReply, "omitted answer"):
                    check_permission(self.reply, status, self.ask_by)

    def test_expired_with_changed_deadline_fails(self):
        self.reply["askBy"] = "2026-01-01T12:00:07Z"
        with self.assertRaisesRegex(InvalidReply, "wrong askBy"):
            check_permission(self.reply, "expired", self.ask_by)

    def test_answer_after_ceiling_fails(self):
        with self.assertRaisesRegex(InvalidReply, "requested limit"):
            check_limit("2026-01-01T12:00:06.001Z", "useBy",
                        (self.ask_by - 1, self.ask_by - 0.9), 2, self.ask_by)


class TimingWindowTest(unittest.TestCase):
    def test_late_reply_reports_missed_window(self):
        with patch("personal_check.time.time", side_effect=[9, 11]):
            with self.assertRaisesRegex(FixtureError, "missed the timing window"):
                with before(10, "read before expiry"):
                    raise InvalidReply("expected active permission")


if __name__ == "__main__":
    unittest.main()
