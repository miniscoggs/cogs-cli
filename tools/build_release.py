#!/usr/bin/env python3
"""Build the cogs that a release holds for this computer's system, and pack it.

    python tools/build_release.py

Leaves target/release-archives/cogs-<version>-<host>.tar.gz, or .zip on Windows. Linux gets one
static program, which needs musl-gcc to build (the package musl-tools), and macOS one program for
both processors.
"""

import os
import platform
import shutil
import subprocess
import sys

from licenses import write_licenses
from release_common import (HOSTS, REPO_ROOT, TARGET_DIR, ReleaseError, output_of,
                            package_version)

ARCHIVES = TARGET_DIR / "release-archives"


def run(*command, **more_environment):
    print(f"== {' '.join(command)}", flush=True)
    finished = subprocess.run(command, cwd=REPO_ROOT, env={**os.environ, **more_environment})
    if finished.returncode != 0:
        raise ReleaseError(f"{command[0]} failed")


def build(targets, environment, program_name):
    """Returns the path of the built program."""
    run("rustup", "target", "add", *targets)
    programs = []
    for target in targets:
        run("cargo", "build", "--release", "--locked", "--target", target, **environment)
        programs.append(TARGET_DIR / target / "release" / program_name)
    if len(programs) == 1:
        return programs[0]
    universal = TARGET_DIR / program_name
    run("lipo", "-create", "-output", str(universal), *map(str, programs))
    return universal


def check(program, version, host):
    if host == "linux-x64" and "INTERP" in output_of("readelf", "--program-headers", str(program)):
        raise ReleaseError(f"{program} is not static")
    if host == "macos-universal":
        run("lipo", str(program), "-verify_arch", "arm64", "x86_64")
    said = output_of(str(program), "--version")
    if not said.startswith(f"cogs {version} "):
        raise ReleaseError(f"{program} says it is {said}")


def pack(program, name, host, targets):
    """Packs a folder called `name`, which holds the program and what goes with it."""
    folder = ARCHIVES / name
    shutil.rmtree(ARCHIVES, ignore_errors=True)
    folder.mkdir(parents=True)
    shutil.copy(program, folder)
    for document in ("LICENSE", "README.md", "CHANGELOG.md"):
        shutil.copy(REPO_ROOT / document, folder)
    write_licenses(host, targets, folder)
    archive_format = "zip" if platform.system() == "Windows" else "gztar"
    archive = shutil.make_archive(str(folder), archive_format, ARCHIVES, name)
    shutil.rmtree(folder)
    return archive


def main():
    try:
        host, targets, environment = HOSTS[platform.system()]
        version = package_version()
        program = build(targets, environment, "cogs.exe" if host == "windows-x64" else "cogs")
        check(program, version, host)
        print(f"packed {pack(program, f'cogs-{version}-{host}', host, targets)}")
    except (ReleaseError, OSError) as error:
        print(f"build_release: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
