#!/usr/bin/env python3
"""Lint the GitHub Actions workflows with the pinned actionlint, the version the engine uses.

    python tools/lint_workflows.py

Downloads rhysd/actionlint's release for this computer into target/ once and checks its SHA-256.
Runs on Linux on x64 only. actionlint also checks the workflows' scripts when shellcheck is there.
"""

import hashlib
import io
import platform
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
VERSION = "1.7.12"
URL = (f"https://github.com/rhysd/actionlint/releases/download/v{VERSION}/"
       f"actionlint_{VERSION}_linux_amd64.tar.gz")
SHA256 = "8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8"
PROGRAM = REPO_ROOT / "target" / f"actionlint-{VERSION}"


def fetch():
    print(f"== downloading {URL}", flush=True)
    with urllib.request.urlopen(URL) as response:
        archive = response.read()
    digest = hashlib.sha256(archive).hexdigest()
    if digest != SHA256:
        sys.exit(f"lint_workflows: {URL} has SHA-256 {digest}, expected {SHA256}")
    PROGRAM.parent.mkdir(exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as package:
        PROGRAM.write_bytes(package.extractfile("actionlint").read())
    PROGRAM.chmod(0o755)


def main():
    if (platform.system(), platform.machine()) != ("Linux", "x86_64"):
        sys.exit("lint_workflows: runs on Linux on x64 only")
    if not PROGRAM.is_file():
        fetch()
    return subprocess.run([str(PROGRAM)], cwd=REPO_ROOT).returncode


if __name__ == "__main__":
    sys.exit(main())
