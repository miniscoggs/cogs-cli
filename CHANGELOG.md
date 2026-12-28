# Changelog

What changed in `cogs`, the command-line tool, written for someone making a game with it. The engine has [a changelog of its own](https://github.com/miniscoggs/cogs-engine/blob/main/CHANGELOG.md).

Versions are semantic. They stay at 0.x while the commands settle, and a new minor version may change them.

## 0.1.0

The first version, for Windows and Linux on x64 and for macOS on both processors.

### Added

- **`cogs new`** makes a small game to start from, with the newest engine or the one you name.
- **`cogs build`, `cogs test` and `cogs run`** build a game for Windows, macOS or the web, test it, and play it. A game for the web is served to your own browser. `cogs run --watch` updates a running game as you save.
- **`cogs fetch`** downloads the engine version a game asks for and the tools that build it, CMake, Ninja, Node, Python and Emscripten, each checked against its SHA-256. The other commands do the same when something is missing.
- **One cache for all your games**, in `.cogs` in your home folder. `cogs cache list` shows what is in it and `cogs cache clean` removes what you no longer want.
- **`cogs doctor`** says what this computer has and what would stop a build.
- **`cogs self update`** replaces `cogs` with its newest version.
- **Install scripts**, `install.sh` and `install.ps1`.
- **The licences of everything built into `cogs`**, in `LICENSES.txt` and `LICENSES-rust-library.html` beside the program in each archive.

### Known limits

- Your system's own compiler is yours to install: Visual Studio's C++ tools on Windows, the Xcode command line tools on macOS.
- On Linux a game can be built for the web only.
- The programs are not signed, so Windows or macOS may ask before starting one you downloaded with a browser.
- There is no package for winget, Homebrew or another package manager.
