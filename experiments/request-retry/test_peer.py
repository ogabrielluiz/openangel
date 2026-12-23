"""Behavior at the boundary between the prototype and the SDK transport."""

import base64
import fcntl
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import peer


def grant(**fields):
    return 200, {"token_type": "Bearer", "access_token": "fixture", "expires_in": 3600, **fields}


def trial(prefix="1800000000"):
    return grant(openangel_request_profiles=["retry-2"], openangel_retry_prefix=prefix)


class PeerTest(unittest.TestCase):
    def test_whole_lifetimes_for_both_profiles(self):
        for token, path in ((grant(), peer.PLAIN), (trial(), peer.KEYED)):
            for lifetime in (3600, 3600.0, 1.5, True, None, 0, -1, "3600"):
                with self.subTest(path=path, lifetime=lifetime):
                    reply = 200, dict(token[1], expires_in=lifetime)
                    with patch.object(peer, "send", return_value=reply):
                        result = peer.authorize("fixture", "credentials")
                    if lifetime == 3600:
                        self.assertIsNotNone(result)
                        self.assertEqual(result.path, path)
                    else:
                        self.assertIsNone(result)

    def test_basic_uses_form_encoding_for_each_part(self):
        encoded = peer.basic("client~*", "a+b :").split()[1]
        self.assertEqual(base64.b64decode(encoded), b"client%7E*:a%2Bb+%3A")

    def test_unusable_reply_is_retried_only_for_zero_on_the_keyed_path(self):
        for token, reply, expected in (
            (grant(), (0, None), 1),
            (trial(), (201, None), 1),
            (trial(), (0, None), 2),
        ):
            with patch.object(peer, "send", side_effect=[token, reply, reply]) as send:
                self.assertEqual(peer.start("fixture", "credentials", {}), ("stopped", None))
                self.assertEqual(send.call_count - 1, expected)

    def test_loss_then_renewal_preserves_the_first_key(self):
        replies = [trial(), (0, None), (401, None), trial("1800000001"), (0, None)]
        with patch.object(peer, "send", side_effect=replies) as send:
            self.assertEqual(peer.start("fixture", "credentials", {}), ("stopped", None))
        requests = [call.kwargs["body"] for call in send.call_args_list if call.args[1] == peer.KEYED]
        self.assertEqual(len(requests), 3)
        self.assertTrue(requests[0]["key"].startswith("1800000000."))
        self.assertEqual(requests, [requests[0]] * 3)


class PendingTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.action = Path(folder.name) / "connect"
        self.terms = {"account": "resident@example.test", "question": "Where would you sit?",
                      "purpose": "Choose a bench", "lastsSeconds": 120, "stopWithinSeconds": 15}
        self.inputs = dict(origin="https://issuer.example", credentials=peer.basic("guide", "sample-secret"),
                           terms=self.terms, session="original-session", action=self.action)

    def restore_before_reply(self):
        snapshot = []

        def exchange(origin, path, **kwargs):
            if path == peer.KEYED:
                snapshot.append((self.action.read_bytes(), kwargs["body"]))
                return 201, None
            return trial()

        with patch.object(peer, "send", side_effect=exchange):
            peer.start(**self.inputs)
        (record, original), = snapshot
        self.action.write_bytes(record)
        return original

    def test_only_the_same_action_can_recover_and_only_once(self):
        original = self.restore_before_reply()
        record = self.action.read_bytes()
        self.assertEqual(self.action.stat().st_mode & 0o777, 0o600)
        for value in ("fixture", "sample-secret", self.inputs["credentials"], self.inputs["session"],
                      self.inputs["origin"], self.terms["account"], self.terms["question"], self.terms["purpose"]):
            self.assertTrue(value.encode() not in record)
        copy = self.action.with_name("other-click")
        copy.write_bytes(record)
        copy.chmod(0o600)
        changes = [dict(origin="https://elsewhere.example"), dict(credentials=peer.basic("other", "sample-secret")),
                   dict(credentials=peer.basic("guide", "different")), dict(action=copy), dict(session="another"),
                   dict(session="")]
        for name, value in self.terms.items():
            changed = value + 1 if type(value) is int else value + " changed"
            changes.append(dict(terms={**self.terms, name: changed}))
        with patch.object(peer, "send") as send:
            for change in changes:
                self.assertEqual(peer.start(**{**self.inputs, **change}, resume=True), ("stopped", None))
            self.assertEqual(peer.start(**self.inputs), ("stopped", None))
            send.assert_not_called()
        reordered = dict(reversed(self.terms.items()))
        with patch.object(peer, "send", side_effect=[trial("1800000042"), (0, None)]) as send:
            self.assertEqual(peer.start(**dict(self.inputs, terms=reordered), resume=True), ("stopped", None))
            self.assertEqual(send.call_count, 2)
            self.assertTrue(send.call_args.kwargs["body"] == original)
        self.assertFalse(self.action.read_bytes())
        with patch.object(peer, "send") as send:
            self.assertEqual(peer.start(**self.inputs, resume=True), ("stopped", None))
            send.assert_not_called()

    def test_missing_corrupt_or_unsafe_record_stops_before_authentication(self):
        def refused():
            with patch.object(peer, "send") as send:
                self.assertEqual(peer.start(**self.inputs, resume=True), ("stopped", None))
                send.assert_not_called()

        refused()
        self.restore_before_reply()
        data = self.action.read_bytes()
        for invalid in (b"", data[:-1], data + b"extra", bytes([data[0] ^ 1]) + data[1:]):
            self.action.write_bytes(invalid)
            refused()
        self.action.write_bytes(data)
        self.action.chmod(0o644)
        refused()
        self.action.chmod(0o600)
        alias = self.action.with_name("alias")
        os.link(self.action, alias)
        refused()
        self.action.unlink()
        self.action.symlink_to(alias)
        refused()
        self.assertTrue(alias.read_bytes() == data)

    def test_failed_persistence_prevents_the_post(self):
        with patch.object(peer, "send", return_value=trial()) as send:
            with patch("pending.os.fsync", side_effect=[None, OSError(), None]):
                self.assertEqual(peer.start(**self.inputs), ("stopped", None))
            self.assertEqual([call.args[1] for call in send.call_args_list], ["/openangel/token"])
            self.assertEqual(self.action.stat().st_size, 0)

    def test_a_failed_cleanup_keeps_a_confirmed_reply(self):
        reply = {"request": "h" * 43, "decideBy": "2099-01-01T00:00:00Z"}
        with patch.object(peer, "send", side_effect=[trial(), (201, reply)]):
            with patch("pending.os.fsync", side_effect=[None, None, OSError()]):
                self.assertEqual(peer.start(**self.inputs), ("open", reply))

    def test_changing_the_callers_account_during_authorization_cannot_change_the_click(self):
        account = self.terms["account"]
        submitted = []

        def exchange(origin, path, **kwargs):
            if path == peer.KEYED:
                submitted.append(kwargs["body"]["request"]["account"])
                return 0, None
            self.terms["account"] = "other@example.test"
            return trial()

        with patch.object(peer, "send", side_effect=exchange):
            peer.start(**self.inputs)
        self.assertEqual(submitted, [account, account])

    def test_a_crash_while_renewing_cannot_renew_again(self):
        records = []

        def exchange(origin, path, **kwargs):
            if path == peer.KEYED:
                return 401, None
            records.append(self.action.read_bytes())
            return trial()

        with patch.object(peer, "send", side_effect=exchange):
            peer.start(**self.inputs)
        _, while_renewing = records
        self.action.write_bytes(while_renewing)
        with patch.object(peer, "send", side_effect=[trial(), (401, None)] * 2) as send:
            self.assertEqual(peer.start(**self.inputs, resume=True), ("stopped", None))
            self.assertEqual(send.call_count, 2)

    def test_a_resume_cannot_take_the_record_of_a_live_attempt(self):
        rivals = []

        def exchange(origin, path, **kwargs):
            if path != peer.KEYED:
                return trial()
            record = self.action.read_bytes()
            with patch.object(peer, "send", return_value=(0, None)) as send:
                rivals.append(peer.start(**self.inputs, resume=True))
                send.assert_not_called()
            self.assertTrue(record and self.action.read_bytes() == record)
            return 201, None

        with patch.object(peer, "send", side_effect=exchange):
            peer.start(**self.inputs)
        self.assertEqual(rivals, [("stopped", None)])

    def test_a_resume_that_comes_too_early_cannot_end_a_new_click(self):
        create, lock, rivals = os.open, fcntl.flock, []
        self.addCleanup(lambda: [os.close(rival) for rival in rivals])

        def create_with_rival(path, flags, *mode):
            file = create(path, flags, *mode)
            if flags & os.O_EXCL:
                rivals.append(create(path, os.O_RDWR))
                lock(rivals[0], fcntl.LOCK_EX)
            return file

        def rival_leaves_if_asked_to_wait(file, operation):
            if not operation & fcntl.LOCK_NB:
                os.close(rivals.pop())
            lock(file, operation)

        with (patch("pending.os.open", create_with_rival), patch("pending.fcntl.flock", rival_leaves_if_asked_to_wait),
              patch.object(peer, "send", side_effect=[trial(), (201, None)]) as send):
            peer.start(**self.inputs)
            self.assertEqual(send.call_count, 2)
        self.assertFalse(rivals)

    def test_a_completed_attempt_cannot_be_resumed(self):
        for response in ((0, None), (201, None), (409, None), (429, None), (503, None)):
            inputs = dict(self.inputs, action=self.action.with_name(str(response[0])))
            with patch.object(peer, "send", side_effect=[trial(), response, response]) as send:
                self.assertEqual(peer.start(**inputs), ("stopped", None))
                self.assertEqual(send.call_count, 3 if response[0] == 0 else 2)
                self.assertFalse(inputs["action"].read_bytes())
                send.reset_mock()
                self.assertEqual(peer.start(**inputs, resume=True), ("stopped", None))
                send.assert_not_called()
