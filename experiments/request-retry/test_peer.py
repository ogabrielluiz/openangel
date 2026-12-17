"""Behavior at the boundary between the prototype and the SDK transport."""

import base64
import unittest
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
