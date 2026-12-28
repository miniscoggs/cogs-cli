#!/usr/bin/env python3
"""Check formatting, lint, run the tests and collect the licence notices of a release.

    python tools/verify.py             what must pass before every commit
    python tools/verify.py --e2e       also lint the workflows, on Linux, and the slow end-to-end run,
                                       which downloads real tools, then makes, builds and tests a game
    python tools/verify.py --e2e-only  nothing but that run

The end-to-end run needs git and an engine: a checkout beside this repository, or the one that
COGS_E2E_ENGINE_DIR names. On Linux it also plays the game, for which it needs Node with Playwright
and its Chromium, and leaves pictures in target/end_to_end_debug.png and target/end_to_end_release.png.
It starts with nothing downloaded, unless COGS_E2E_DIR names a folder to work in: the tools and
libraries that an earlier run left there are used again.

Exits non-zero on the first failure. Needs a C compiler and Rust: rust-toolchain.toml names the
version, and rustup installs it when it is missing. The tests never touch the cache in your home
folder.
"""

import argparse
import os
import platform
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
STEPS = (
    ("cargo", "fmt", "--check"),
    ("cargo", "clippy", "--locked", "--all-targets", "--", "--deny", "warnings"),
    ("cargo", "test", "--locked"),
    (sys.executable, "tools/licenses.py"),
)
LINT_WORKFLOWS = (sys.executable, "tools/lint_workflows.py")
END_TO_END = ("cargo", "test", "--locked", "--test", "end_to_end", "--", "--ignored", "--nocapture")

# an Emscripten that does not work: a build that fails has used the user's instead of the cache's
BROKEN_EMSCRIPTEN = {
    name: str(REPO_ROOT / "target" / "no-emscripten")
    for name in ("EMSDK", "EMSDK_PYTHON", "EM_CONFIG", "EM_LLVM_ROOT", "EM_BINARYEN_ROOT")
}


def main():
    parser = argparse.ArgumentParser(description="Check formatting, lint, run the tests and "
                                                 "collect the licence notices of a release.")
    parser.add_argument("--e2e", action="store_true",
                        help="also the slow end-to-end run, which builds a game with real tools")
    parser.add_argument("--e2e-only", action="store_true", help="only the end-to-end run")
    options = parser.parse_args()
    steps = [] if options.e2e_only else list(STEPS)
    if options.e2e:
        if platform.system() == "Linux":  # the pinned actionlint is Linux's
            steps.append(LINT_WORKFLOWS)
    if options.e2e or options.e2e_only:
        steps.append(END_TO_END)

    # for a test that forgets to set its own
    environment = {**os.environ, "COGS_HOME": str(REPO_ROOT / "target" / "cogs-home")}
    environment.update(BROKEN_EMSCRIPTEN)
    for step in steps:
        print(f"== {' '.join(step)}", flush=True)
        try:
            exit_code = subprocess.run(step, cwd=REPO_ROOT, env=environment).returncode
        except FileNotFoundError:
            print("verify: cargo is not installed, get it from https://rustup.rs", file=sys.stderr)
            return 1
        if exit_code != 0:
            print(f"verify: {' '.join(step)} failed", file=sys.stderr)
            return 1
    print("verify: all passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
