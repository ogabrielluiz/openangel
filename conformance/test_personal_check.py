from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

from personal_check import (
    APPROVED, PERMISSIONS, TERMS, Agent, FixtureError, InvalidReply, before, check_limit,
    check_expired_first_read, check_open_limit, check_permission, wire_time,
)


class StartupDiagnosticTest(unittest.TestCase):
    def test_missing_program_names_the_personal_agent(self):
        with tempfile.TemporaryDirectory() as directory:
            missing = Path(directory) / "fixture-missing-executable"
            result = subprocess.run(
                [sys.executable, "-I", "-B", str(Path(__file__).with_name("personal_check.py")),
                 "--agent", str(missing)],
                capture_output=True, text=True, check=False,
            )
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, "")
        self.assertEqual(result.stderr, "ERROR could not start the personal agent (FileNotFoundError)\n")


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

    @patch("builtins.print")
    def test_expired_first_read_uses_request_without_any_prior_read(self, output):
        agent = Mock()
        approval = (self.ask_by - 1, self.ask_by - 1)
        agent.approve.return_value = "p", "r", self.ask_by + 2, approval
        agent.read.return_value = self.reply, (self.ask_by, self.ask_by)
        with patch("personal_check.wait_past") as wait, patch("personal_check.time.time", return_value=self.ask_by):
            check_expired_first_read(agent)
        wait.assert_called_once_with(self.ask_by)
        agent.read.assert_called_once_with("p", request="r")
        output.assert_called_once()

    def test_no_delayed_first_read_after_decision_window_closes(self):
        agent = Mock()
        approval = (self.ask_by - 1, self.ask_by - 1)
        agent.approve.return_value = "p", "r", self.ask_by, approval
        with patch("personal_check.wait_past"), patch("personal_check.time.time", return_value=self.ask_by):
            with self.assertRaisesRegex(FixtureError, "first read after askBy"):
                check_expired_first_read(agent)
        agent.read.assert_not_called()

    def test_answer_after_ceiling_fails(self):
        with self.assertRaisesRegex(InvalidReply, "requested limit"):
            check_limit("2026-01-01T12:00:06.001Z", "useBy",
                        (self.ask_by - 1, self.ask_by - 0.9), 2, self.ask_by)


class TimingWindowTest(unittest.TestCase):
    def test_deadline_cannot_run_one_tick_late_or_early(self):
        start = wire_time("2026-01-01T12:00:00Z", "start")
        for seconds in ("01", "03", "02.001", "01.999"):
            for field in ("askBy", "useBy"):
                with self.subTest(field=field, seconds=seconds):
                    with self.assertRaisesRegex(InvalidReply, "requested limit"):
                        check_limit(f"2026-01-01T12:00:{seconds}Z", field, (start, start), 2)

    def test_coarse_clock_may_truncate_within_interval(self):
        start = wire_time("2026-01-01T12:00:00.700Z", "start")
        check_limit("2026-01-01T12:00:02Z", "useBy", (start, start + 0.1), 2)
        with self.assertRaisesRegex(InvalidReply, "requested limit"):
            check_limit("2026-01-01T12:00:03Z", "useBy", (start, start + 0.1), 2)

    def test_late_reply_reports_missed_window(self):
        with patch("personal_check.time.time", side_effect=[9, 11]):
            with self.assertRaisesRegex(FixtureError, "missed the timing window"):
                with before(10, "read before expiry"):
                    raise InvalidReply("expected active permission")


class OpenLimitTest(unittest.TestCase):
    def test_zero_is_not_a_limit(self):
        result = subprocess.run(
            [sys.executable, "-I", "-B", str(Path(__file__).with_name("personal_check.py")),
             "--open-limit", "0"], capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("--open-limit must be positive", result.stderr)

    def test_deadline_passing_during_fill_is_a_fixture_error(self):
        agent = Mock()
        agent.ask.side_effect = [("one", 12), ("two", 10)]
        with patch("personal_check.time.time", return_value=11):
            with self.assertRaisesRegex(FixtureError, "timing window"):
                check_open_limit(agent, Mock(), 2)
        agent.decide.assert_not_called()

    def test_approval_must_free_capacity_before_the_first_read(self):
        agent = Mock()
        agent.ask.side_effect = [("one", 20), InvalidReply("still full")]
        agent.decide.return_value = ("approved", (11, 11))
        with patch("personal_check.time.time", return_value=11):
            with self.assertRaisesRegex(InvalidReply, "still full"):
                check_open_limit(agent, Mock(), 1)
        agent.decide.assert_called_once_with(("one", 20), "keepCurrent")
        agent.read.assert_not_called()


class TransportTest(unittest.TestCase):
    def setUp(self):
        self.agent = Agent(8000)
        self.agent.owner = "Bearer owner"
        client = patch("personal_check.http.client.HTTPConnection")
        self.response = client.start().return_value.getresponse.return_value
        self.addCleanup(client.stop)
        self.response.status = 200
        self.response.read.return_value = b"{}"
        self.headers = {"Content-Type": "Application/JSON; charset=utf-8", "Cache-Control": "no-store"}
        self.response.getheader.side_effect = self.headers.get

    def test_permission_media_type(self):
        for method, path, code in (("GET", PERMISSIONS + "/p", 200), ("POST", PERMISSIONS, 201)):
            self.response.status = code
            self.headers["Content-Type"] = "Application/JSON; charset=utf-8"
            self.agent.request(method, path, "permission", status=code)
            self.headers["Content-Type"] = "text/plain"
            with self.assertRaisesRegex(InvalidReply, "application/json"):
                self.agent.request(method, path, "permission", status=code)

    def test_token_lifetime_and_type(self):
        token = {"access_token": "sample", "token_type": "bearer"}
        for extra in ({}, {"expires_in": True}, {"expires_in": -1}, {"expires_in": 2.5},
                      {"expires_in": 3, "token_type": "other"}):
            self.agent.request = Mock(side_effect=[{"clientSecret": "secret"}, {**token, **extra}])
            with self.subTest(extra=extra), self.assertRaises(InvalidReply):
                self.agent.register()
        self.agent.request = Mock(side_effect=[{"clientSecret": "secret"}, {**token, "expires_in": 3.0}])
        self.agent.register()

    def test_unsupported_owner_control_is_a_fixture_error(self):
        self.response.status = 404
        with self.assertRaisesRegex(FixtureError, "register client"):
            self.agent.register()

    def test_refusal_cannot_return_a_permission(self):
        query = "?iss=http%3A%2F%2F127.0.0.1%3A8000&request=one&permission=unexpected"
        self.agent.control = Mock(return_value={"returnTo": self.agent.return_address + query})
        with self.assertRaisesRegex(InvalidReply, "refusal returned a permission"):
            self.agent.decide(("one", float("inf")), "doNotShare")

    def test_return_names_the_agent_once(self):
        named = "iss=http%3A%2F%2F127.0.0.1%3A8000&"
        others = ("", "iss=&", "iss=https%3A%2F%2Fanother-agent.example&", named[:-1] + "%2F&", named * 2)
        for iss in others:
            self.agent.control = Mock(return_value={
                "returnTo": f"{self.agent.return_address}?{iss}request=one",
            })
            with self.subTest(iss=iss), self.assertRaisesRegex(InvalidReply, "agent's origin in iss"):
                self.agent.decide(("one", float("inf")), "doNotShare")
        self.agent.control = Mock(return_value={"returnTo": f"{self.agent.return_address}?{named}request=one"})
        self.assertIsNone(self.agent.decide(("one", float("inf")), "doNotShare")[0])

    def test_first_read_after_expiry_cannot_return_404(self):
        self.agent.approve = Mock(return_value=("p", "r", 20, (10, 10)))
        self.agent.bearer = Mock(return_value="Bearer test")
        self.response.status = 404
        with patch("personal_check.wait_past"), patch("personal_check.time.time", return_value=12):
            with self.assertRaisesRegex(InvalidReply, "read permission expected HTTP 200, got 404"):
                check_expired_first_read(self.agent)

    def test_renew_token_when_a_short_lifetime_ends(self):
        token = {"access_token": "first", "token_type": "Bearer", "expires_in": 1}
        self.agent.request = Mock(side_effect=[{"clientSecret": "secret"}, token, {**token, "access_token": "new"}])
        with patch("personal_check.time.monotonic", side_effect=[9, 9.9, 10, 10]):
            self.agent.register()
            self.assertEqual(self.agent.bearer(), "Bearer first")
            self.assertEqual(self.agent.bearer(), "Bearer new")


if __name__ == "__main__":
    unittest.main()
