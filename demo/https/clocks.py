"""Sanity-check a host's wall clock against two HTTPS Date headers."""

from datetime import datetime, timezone
import email.utils
import json
import secrets
import subprocess
import time


def check():
    samples = []
    for site in ("https://www.google.com/generate_204", "https://www.apple.com/library/test/success.html"):
        start = time.time()
        headers = subprocess.check_output(
            ["curl", "-q", "-fsSI", "--max-time", "6", "-H", "Cache-Control: no-cache",
             site + "?clock=" + secrets.token_hex(8)], text=True
        )
        end = time.time()
        date = next(h.split(":", 1)[1].strip() for h in headers.splitlines() if h.lower().startswith("date:"))
        remote = email.utils.parsedate_to_datetime(date).timestamp()
        bound = max(abs(end - remote), abs(remote + 1 - start))
        if bound > 10 or end < start:
            raise RuntimeError("Clock comparison failed or the time source returned a stale response.")
        samples.append({"source": site, "max_difference_seconds": round(bound, 3)})
    return {"at": datetime.now(timezone.utc).isoformat(), "samples": samples}


if __name__ == "__main__":
    print(json.dumps(check()))
