#!/usr/bin/env python3
"""Check that everything states one version, then print that release's notes as markdown.

    python tools/release_notes.py [v0.1.0]
    python tools/release_notes.py --print-tag    print the release's tag instead

The version is the one in Cargo.toml. It must be that of the newest section of CHANGELOG.md, which
holds the notes, and of the tag when one is given.
"""

import argparse
import re
import sys

from release_common import REPO_ROOT, ReleaseError, package_version

CHANGELOG = REPO_ROOT / "CHANGELOG.md"


def newest_section():
    """Returns the version and the text of the first section."""
    text = CHANGELOG.read_text(encoding="utf-8")
    found = re.search(r"^## (.+?)\n(.*?)(?=^## |\Z)", text, re.MULTILINE | re.DOTALL)
    if found is None:
        raise ReleaseError(f"{CHANGELOG.name} has no section")
    return found.group(1), found.group(2).strip()


def release_notes(tag):
    version = package_version()
    section_version, notes = newest_section()
    if section_version != version:
        raise ReleaseError(f"Cargo.toml says {version}, but the newest section of "
                           f"{CHANGELOG.name} is for {section_version}")
    if tag is not None and tag != f"v{version}":
        raise ReleaseError(f"Cargo.toml says {version}, but the tag is {tag}")
    return notes


def main():
    parser = argparse.ArgumentParser(description="Check a release's version and print its notes.")
    parser.add_argument("tag", nargs="?", help="the release's tag, eg v0.1.0")
    parser.add_argument("--print-tag", action="store_true", help="print the tag, not the notes")
    options = parser.parse_args()
    try:
        notes = release_notes(options.tag)
        print(f"v{package_version()}" if options.print_tag else notes)
    except ReleaseError as error:
        print(f"release_notes: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
