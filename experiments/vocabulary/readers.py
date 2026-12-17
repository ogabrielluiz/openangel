"""Drive the two company SDKs over loopback, with one receipt per permission."""

import json
import os
import secrets
import select
import subprocess
from contextlib import contextmanager

from openangel import OpenAngel

from compare import HERE
from orchard import CATALOG, choose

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


@contextmanager
def assembly(config, folder):
    def call(op, **args):
        proc.stdin.write(json.dumps({"op": op, **args}) + "\n")
        proc.stdin.flush()
        if not select.select([proc.stdout], [], [], 10)[0]:
            raise TimeoutError("Forum SDK timed out")
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("Forum SDK closed unexpectedly")
        return json.loads(line)

    with subprocess.Popen(
        ["node", HERE / "forum-reader.mjs"], cwd=folder,
        env={"PATH": os.environ["PATH"]}, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, text=True, encoding="utf-8",
    ) as proc:
        try:
            if call("init", **config) != "ready":
                raise RuntimeError("Could not initialize Forum")
            yield call
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                proc.kill()
    if proc.returncode != 0:
        raise RuntimeError("Forum SDK failed to close")
