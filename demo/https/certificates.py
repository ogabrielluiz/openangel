"""Issue short-lived server credentials for a private test, without changing system trust."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile

from gateway import private


def trust_profile(root):
    directory = root / "nss"
    directory.mkdir(mode=0o700)
    db = "sql:" + str(directory.resolve())
    subprocess.run(["certutil", "-N", "-d", db, "--empty-password"], check=True)
    subprocess.run(["certutil", "-A", "-d", db, "-t", "C,,", "-n", "Temporary lab",
                    "-i", str(root / "test-ca.pem"), "-a"], check=True)


def issue(root, host):
    host = private(host)
    root.mkdir(mode=0o700)
    with tempfile.TemporaryDirectory(dir=root) as temp:
        key = Path(temp, "root.key")
        request = Path(temp, "leaf.csr")
        ext = Path(temp, "leaf.ext")

        def openssl(*args):
            subprocess.run(["openssl", *args], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        def new_key(path):
            openssl("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-out", path)

        new_key(key)
        ca = root / "test-ca.pem"
        openssl("req", "-new", "-x509", "-key", key, "-days", "2", "-subj", "/CN=OpenAngel temporary lab",
                "-addext", "basicConstraints=critical,CA:TRUE,pathlen:0", "-addext",
                "keyUsage=critical,keyCertSign,cRLSign", "-addext", "subjectKeyIdentifier=hash", "-out", ca)
        for role, address in (("personal", host), ("meal", "127.0.0.1"), ("cart", "::1")):
            leaf_key = root / (role + ".key")
            new_key(leaf_key)
            openssl("req", "-new", "-key", leaf_key, "-subj", "/CN=" + role, "-out", request)
            ext.write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n"
                           "extendedKeyUsage=serverAuth\nauthorityKeyIdentifier=keyid,issuer\n"
                           f"subjectAltName=IP:{address}\n")
            cert = root / (role + ".pem")
            openssl("x509", "-req", "-in", request, "-CA", ca, "-CAkey", key,
                    "-set_serial", "0x" + os.urandom(16).hex(), "-days", "2", "-extfile", ext, "-out", cert)
            openssl("verify", "-CAfile", ca, "-purpose", "sslserver", "-verify_ip", str(address), cert)
    trust_profile(root)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("host", type=private)
    args = parser.parse_args()
    os.umask(0o077)
    issue(args.directory, args.host)
