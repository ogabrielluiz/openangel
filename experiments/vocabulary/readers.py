"""Drive the two company SDKs over loopback, with one receipt per permission."""

import json
import os
import secrets
import select
import subprocess
import time
from contextlib import contextmanager
from pathlib import Path

from openangel import OpenAngel

from orchard import CATALOG, choose

HERE = Path(__file__).resolve().parent
ACCOUNT = "resident@example.test"


@contextmanager
def studio(config, folder):
    question, purpose = config["question"], config["purpose"]
    app = OpenAngel(config["issuer"], config["address"])
    session = secrets.token_urlsafe()

    def call(op, **args):
        if op == "start":
            return reader.start(session)
        if op == "finish":
            return reader.finish(session, args["callback"])
        if op == "sync":
            return reader.sync()
        if op != "view":
            raise ValueError(op)
        current = reader.current()
        return {
            "state": current.state, "version": current.version,
            "paragraph": current.paragraph, "useBy": current.use_by,
            "raw": choose(question, purpose, current.paragraph, CATALOG),
            "local": choose(question, config["canonical"], current.paragraph, CATALOG),
        }

    with app.recipient(
        app.credentials("orchard", config["secret"]), account=ACCOUNT, question=question,
        purpose=purpose, facts_path=folder / "receipt.json",
        stop_within_seconds=config["stop"], auto_refresh=False,
    ) as reader:
        yield call


def read_reply(fd, timeout=10):
    until = time.monotonic() + timeout
    reply = bytearray()
    while len(reply) < 65536:
        remaining = until - time.monotonic()
        if remaining <= 0 or not select.select([fd], [], [], remaining)[0]:
            raise TimeoutError("Forum SDK timed out")
        chunk = os.read(fd, 65536 - len(reply))
        if not chunk:
            raise RuntimeError("Forum SDK closed unexpectedly")
        reply.extend(chunk)
        if b"\n" in chunk:
            return json.loads(reply)
    raise RuntimeError("Forum SDK reply too large")


@contextmanager
def assembly(config, folder):
    def call(op, **args):
        proc.stdin.write((json.dumps({"op": op, **args}) + "\n").encode())
        proc.stdin.flush()
        return read_reply(proc.stdout.fileno())

    with subprocess.Popen(
        ["node", HERE / "forum-reader.mjs"], cwd=folder,
        env={"PATH": os.environ["PATH"]}, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as proc:
        try:
            if call("init", **config) != "ready":
                raise RuntimeError("Could not initialize Forum")
            yield call
        except BaseException:
            proc.kill()
            raise
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                proc.kill()
    if proc.returncode != 0:
        raise RuntimeError("Forum SDK failed to close")
