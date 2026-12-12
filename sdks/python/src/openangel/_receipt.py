from __future__ import annotations

import json
import os
import stat
import tempfile
from dataclasses import asdict, dataclass
from hashlib import sha256
from pathlib import Path

from ._wire import HANDLE, MAX_VERSION, OpenAngelError


@dataclass(frozen=True)
class Receipt:
    id: str
    received: int
    state: str


class ReceiptFile:
    def __init__(self, path: str | Path, context: list[str | int]):
        if not str(path).strip():
            raise OpenAngelError("Provide a private receipt path.")
        self.path = Path(path).absolute()
        binding = json.dumps(context, ensure_ascii=False, separators=(",", ":")).encode()
        self.header = {"format": "openangel-receipt-1", "binding": sha256(binding).hexdigest()}

    def _exists(self) -> bool:
        try:
            info = self.path.lstat()
        except FileNotFoundError:
            return False
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size > 4096:
            raise ValueError
        return True

    def read(self) -> Receipt | None:
        try:
            if not self._exists():
                return None
            with os.fdopen(os.open(self.path, os.O_RDONLY | os.O_NOFOLLOW), "rb") as source:
                content = json.loads(source.read(4097).decode())
            if not isinstance(content, dict) or "permission" not in content:
                raise ValueError
            item = content.pop("permission")
            if content != self.header:
                raise ValueError
            if item is None:
                return None
            if not isinstance(item, dict) or set(item) != {"id", "received", "state"}:
                raise ValueError
            if (
                not isinstance(item["id"], str)
                or not HANDLE.fullmatch(item["id"])
                or type(item["received"]) is not int
                or not 0 <= item["received"] <= MAX_VERSION
                or item["state"] not in ("revoked", "ended", "expired", "cleared")
            ):
                raise ValueError
            return Receipt(**item)
        except (OSError, ValueError, RecursionError):
            raise OpenAngelError("Untrusted or mismatched receipt. Keep this connection offline.") from None

    def write(self, receipt: Receipt | None) -> None:
        entry = dict(self.header, permission=asdict(receipt) if receipt else None)
        try:
            self.path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            self._exists()
            with tempfile.NamedTemporaryFile(dir=self.path.parent, delete=False) as output:
                try:
                    output.write(json.dumps(entry, separators=(",", ":")).encode())
                    output.flush()
                    os.fsync(output.fileno())
                    os.replace(output.name, self.path)
                finally:
                    Path(output.name).unlink(missing_ok=True)
            directory = os.open(self.path.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
        except (OSError, ValueError):
            raise OpenAngelError("Receipt write failed. Keep this connection offline.") from None
