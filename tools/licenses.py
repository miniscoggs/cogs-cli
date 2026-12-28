#!/usr/bin/env python3
"""Collect the licence notices of everything that is linked into cogs.

    python tools/licenses.py    check that every host's program has its notices, and leave them in
                                target/licenses/<host>/

The crates are the ones Cargo.lock gives each host's program, with the licence files they are
published with. Rust's standard library brings its own list, a file of the Rust toolchain. The static
program for Linux also holds musl and LLVM's libunwind, which Rust ships for it.
"""

import json
import re
import sys
from pathlib import Path

from release_common import HOSTS, TARGET_DIR, ReleaseError, output_of

NOTICES = "LICENSES.txt"
RUST_NOTICES = "LICENSES-rust-library.html"
LICENCE_FILE = re.compile(r"((un)?licen[cs]e|copying|copyright|notice)([-_].*)?(\.txt|\.md)?",
                          re.IGNORECASE)
MUSL_TARGET = "x86_64-unknown-linux-musl"
MUSL_VERSION = "1.2.5"
MUSL_NOTICE = Path(__file__).resolve().parent / "licenses" / f"musl-{MUSL_VERSION}.txt"
RUST_TEXTS = ("Apache-2.0", "MIT", "BSD-2-Clause", "LLVM-exception", "Unicode-3.0")
RULE = "=" * 80


def sysroot():
    return Path(output_of("rustc", "--print", "sysroot").strip())


def cargo_packages():
    """Returns cargo's description of each package in Cargo.lock, by name and version."""
    found = json.loads(output_of("cargo", "metadata", "--locked", "--format-version", "1"))
    return {(package["name"], package["version"]): package for package in found["packages"]}


def linked_crates(targets):
    """Returns the name and version of each crate in the program, cogs itself left out."""
    crates = set()
    for target in targets:
        # not `cargo metadata`, which also lists crates that no enabled feature asks for
        tree = output_of("cargo", "tree", "--locked", "--target", target, "--prefix", "none",
                         "--edges", "normal,no-proc-macro", "--format", "{p}")
        for line in tree.splitlines():
            name, version = line.split()[:2]
            crates.add((name, version.removeprefix("v")))
    return sorted(crate for crate in crates if crate[0] != "cogs-cli")


def read_text(path):
    return path.read_text(encoding="utf-8").strip("\n")


def crate_texts(package):
    """Returns the texts in the crate's licence files, those of C code inside it included."""
    folder = Path(package["manifest_path"]).parent
    texts = [read_text(path) for path in sorted(folder.rglob("*"))
             if LICENCE_FILE.fullmatch(path.name) and path.is_file()]
    if not any(texts):
        raise ReleaseError(f"{package['name']} {package['version']} has no licence text")
    return texts


def linux_parts(rust_folder):
    """Returns the parts of the static program that are not crates, as a crate's are described."""
    libraries = sysroot() / "lib" / "rustlib" / MUSL_TARGET / "lib" / "self-contained"
    libc = libraries / "libc.a"
    if libc.is_file() and f"\0{MUSL_VERSION}\0".encode() not in libc.read_bytes():
        raise ReleaseError(f"{libc} is not musl {MUSL_VERSION}: replace {MUSL_NOTICE.name}")
    texts = rust_folder / "licenses"
    return [
        (f"musl {MUSL_VERSION}", "MIT", [read_text(MUSL_NOTICE)]),
        ("LLVM libunwind", "Apache-2.0 WITH LLVM-exception",
         [read_text(texts / "Apache-2.0.txt"), read_text(texts / "LLVM-exception.txt")]),
    ]


def notices(parts):
    """Returns the notices file: a list of the parts, then each distinct text once."""
    numbers = {}
    lines = []
    for name, licence, texts in parts:
        used = [numbers.setdefault(text, len(numbers) + 1) for text in texts]
        lines.append(f"{name}\n    {licence}\n    texts {', '.join(map(str, dict.fromkeys(used)))}")
    sections = [f"{RULE}\nText {number}\n{RULE}\n\n{text}" for text, number in numbers.items()]
    return "\n".join([
        "cogs is under the MIT licence, see LICENSE. The program also holds the parts listed here,",
        "each with its licence and the numbers of the texts below that came with it.",
        f"{RUST_NOTICES} has the notices of the crates inside Rust's standard library.",
        "", *lines, "", "\n\n".join(sections), ""])


def write_licenses(host, targets, folder):
    """Writes the notices of the host's program into the folder."""
    rust_folder = sysroot() / "share" / "doc" / "rust"
    packages = cargo_packages()
    parts = []
    for name, version in linked_crates(targets):
        package = packages[name, version]
        parts.append((f"{name} {version}", package["license"], crate_texts(package)))
    rust_version = output_of("rustc", "--version").split()[1]
    parts.append((f"Rust's standard library {rust_version}", "MIT OR Apache-2.0, and others",
                  [read_text(rust_folder / "licenses" / f"{name}.txt") for name in RUST_TEXTS]))
    if host == "linux-x64":
        parts += linux_parts(rust_folder)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / NOTICES).write_text(notices(parts), encoding="utf-8", newline="\n")
    (folder / RUST_NOTICES).write_bytes((rust_folder / "COPYRIGHT-library.html").read_bytes())
    return len(parts)


def main():
    try:
        for host, targets, _ in HOSTS.values():
            count = write_licenses(host, targets, TARGET_DIR / "licenses" / host)
            print(f"{host}: the notices of {count} parts")
    except (ReleaseError, OSError) as error:
        print(f"licenses: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
