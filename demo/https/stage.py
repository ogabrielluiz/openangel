"""Install both offline SDK packages in a new private exercise directory."""

import argparse
from hashlib import sha256
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
BENTO = HERE.parents[1] / "implementations/bento/src"
NODE = "openangel-sdk-0.1.0-alpha.1.tgz"
PYTHON = "openangel_sdk-0.1.0a1-py3-none-any.whl"


def copy_packages(source, target):
    checks = {}
    for line in (source / "SHA256SUMS").read_text().splitlines():
        match = re.fullmatch(r"([a-f0-9]{64})  (\S+)", line)
        if not match or match[2] not in {NODE, PYTHON} or match[2] in checks:
            raise ValueError("Unexpected SDK checksum manifest.")
        checks[match[2]] = match[1]
    if set(checks) != {NODE, PYTHON}:
        raise ValueError("Missing SDK checksum.")
    target.mkdir(mode=0o700)
    for name, expected in checks.items():
        path = target / name
        shutil.copyfile(source / name, path)
        if sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError("SDK checksum mismatch.")
    shutil.copyfile(source / "SHA256SUMS", target / "SHA256SUMS")


def stage(work, packages):
    if sys.prefix == sys.base_prefix or Path(sys.prefix).resolve() != work / "venv":
        raise ValueError("Run this with the dedicated work/venv Python.")
    if work.stat().st_mode & 0o077:
        raise ValueError("Use an owner-only work directory.")
    apps = work / "apps"
    copy_packages(packages, apps)
    for name in ("pick.ts", "menu.ts"):
        shutil.copyfile(BENTO / name, apps / name)
    for name in ("app.js", "cart.py", "meal.mts", "page.html", "style.css"):
        shutil.copyfile(HERE / name, apps / name)
    (apps / "package.json").write_text('{"name":"private-deployment","private":true,"type":"module"}\n')
    subprocess.run(["npm", "install", "--offline", "--ignore-scripts", "--no-fund", "--no-audit",
                    "--no-package-lock", "./" + NODE], cwd=apps, check=True)
    subprocess.run(["uv", "pip", "install", "--python", sys.executable, "--no-index", "--no-deps",
                    "--reinstall", str(apps / PYTHON)], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument("packages", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    stage(args.work.resolve(), args.packages.resolve())
