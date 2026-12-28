"""What the release scripts share: the hosts a release is for, the version and running programs."""

import subprocess
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
TARGET_DIR = REPO_ROOT / "target"
MACOS_MINIMUM = "12.0"  # the engine's own

# the host's name in the archive, the Rust targets it is made of, and more environment
HOSTS = {
    "Linux": ("linux-x64", ["x86_64-unknown-linux-musl"], {}),
    "Darwin": ("macos-universal", ["aarch64-apple-darwin", "x86_64-apple-darwin"],
               {"MACOSX_DEPLOYMENT_TARGET": MACOS_MINIMUM}),
    # or it would need Visual Studio's runtime, which not every computer has
    "Windows": ("windows-x64", ["x86_64-pc-windows-msvc"],
                {"RUSTFLAGS": "-C target-feature=+crt-static"}),
}


class ReleaseError(Exception):
    pass


def package_version():
    with open(REPO_ROOT / "Cargo.toml", "rb") as file:
        return tomllib.load(file)["package"]["version"]


def output_of(*command):
    finished = subprocess.run(command, cwd=REPO_ROOT, capture_output=True, encoding="utf-8")
    if finished.returncode != 0:
        raise ReleaseError(f"{' '.join(command)} failed:\n{finished.stderr.strip()}")
    return finished.stdout
