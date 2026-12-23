"""A single private file per Connect action in the company experiment."""

import fcntl
import hmac
import json
import os
import re
import stat
from contextlib import contextmanager
from pathlib import Path


class Pending:
    def __init__(self, file, binding):
        self.file = file
        self.binding = binding

    def remember(self, key, renewed):
        data = f"{key}:{int(renewed)}".encode("ascii")
        record = data + hmac.digest(self.binding, data, "sha256")
        self.file.seek(0)
        if self.file.write(record) != len(record):
            raise OSError("Incomplete retry record")
        os.fsync(self.file.fileno())

    def recover(self):
        record = self.file.read(128)
        data, tag = record[:-32], record[-32:]
        fields = re.fullmatch(rb"([0-9]{10}\.[0-9a-f]{32}):([01])", data)
        if not fields or not hmac.compare_digest(tag, hmac.digest(self.binding, data, "sha256")):
            return None
        self.spend()
        return fields[1].decode("ascii"), fields[2] == b"1"

    def spend(self):
        if os.fstat(self.file.fileno()).st_size:
            self.file.truncate(0)
            os.fsync(self.file.fileno())


@contextmanager
def claim(action, session, origin, credentials, terms, resume):
    path = Path(action).absolute()
    context = json.dumps(["retry-2", str(path), session, origin, terms], sort_keys=True).encode()
    binding = hmac.digest(credentials.encode(), context, "sha256")
    flags = os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK
    if not resume:
        flags |= os.O_CREAT | os.O_EXCL
    with os.fdopen(os.open(path, flags, 0o600), "r+b", buffering=0) as file:
        # An early resume can lock the new file first. It finds no record and lets go, so the new click waits.
        fcntl.flock(file, fcntl.LOCK_EX | (fcntl.LOCK_NB if resume else 0))
        info = os.fstat(file.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_nlink != 1
                or info.st_uid != os.getuid() or info.st_mode & 0o077):
            raise OSError("Unsafe action file")
        if not resume:
            directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
        yield Pending(file, binding)
