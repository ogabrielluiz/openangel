import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from reading_room import Room


class ReadingRoom(unittest.TestCase):
    def test_loopback_startup_needs_no_hostname_lookup(self):
        with TemporaryDirectory() as folder, patch("socket.getfqdn", side_effect=AssertionError("hostname lookup")):
            with Room("http://127.0.0.1:8081", Path(folder), 0) as room:
                host, port = room.socket.getsockname()[:2]
                self.assertEqual(host, "::1")
                self.assertGreater(port, 0)
                self.assertEqual(room.origin, f"http://[::1]:{port}")
