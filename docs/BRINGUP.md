# Bring-up checklist

Code that was written on Linux with no display and has not run on Windows or macOS yet. Each line is one assumption to check there first. Once a line has been checked, move it to Resolved with its result.

## Windows

- The cache's default folder (`src/cache.rs`): `std::env::home_dir()` is assumed to give `%USERPROFILE%`, so the cache is `%USERPROFILE%\.cogs`.
- `cogs --help` and errors in the old console and in Windows Terminal: colours are assumed to show as colours, not as codes.
- Certificates (`src/download.rs`): Windows' own check is assumed to accept the download hosts, and a certificate it does not know to be reported as rustls's `InvalidCertificate` or `General`. Only then is the file `SSL_CERT_FILE` names tried.
- Unpacking (`src/unpack.rs`): the listed Windows archives hold no links, so refusing them is assumed to stop nothing. Paths inside the cache are assumed to stay short enough for a system without long paths.
- Putting an entry in place (`src/cache.rs`, `put_in_place`): renaming a folder is assumed to work straight after unpacking it. A virus scanner that still has one of its files open would make it fail.
- `file://` addresses are assumed to work as `file:///C:/folder`. `file://C:\folder` does, see `tests/install.rs`.
- The engine's packages (`src/engine.rs`): Node's `npm.cmd` is assumed to start as any program does, with the cache's Node first on `PATH`, and `npm ci` to stay within the length of path Windows allows. `tests/fetch.rs` starts a stand-in `npm.cmd`.
- The tools' programs (`src/tools.rs`): `cmake.exe`, `ctest.exe`, `ninja.exe`, `node.exe`, `npm.cmd` and `python.exe` are assumed to be in the folders `cli.json` names.
- Finding Visual Studio (`src/compiler.rs`): `vswhere.exe` is assumed to be in `Microsoft Visual Studio\Installer` under `%ProgramFiles(x86)%`, and to print `[]` when no Visual Studio has the C++ tools.
- Visual Studio's variables (`src/compiler.rs`): `vcvars64.bat` is assumed to set `INCLUDE` always and `WindowsSdkDir` only when there is a Windows SDK. They are kept in `visual-studio.json` in the cache until Visual Studio's version or folder changes, which assumes that a new Windows SDK alone does not make the kept ones wrong.
- In a Visual Studio prompt for x64 (`src/compiler.rs`): `VSCMD_ARG_TGT_ARCH` is assumed to be `x64`, and that prompt's own variables to be enough.
- Reading a script's variables (`src/captured.rs`): `cmd /u` is assumed to print what `set` and `echo` say as UTF-16, and the quotes in the command line to survive a folder with spaces in its name.
- Installing Emscripten (`src/emscripten.rs`): the SDK's installer is assumed to run with the cache's Python, `emsdk_env.bat` to put the SDK's folders in front of `PATH`, and both to work with a home folder whose name has spaces or accents. `emcc.py --version` is assumed to print the same line as on Linux.
- Building a game (`src/build.rs`): CMake is assumed to take the paths it is given with `/` for `\`, and `cl` to be found on the `PATH` that Visual Studio's script gives. No native build has been made.
- A new version of Visual Studio's compiler (`src/build.rs`): it is assumed to change `VCToolsInstallDir`, which starts the build folder afresh. In a Visual Studio prompt that variable is not looked at.
- `cogs build` and `cogs test` with a stand-in CMake (`tests/build.rs`) are not tested on Windows: a script cannot be a `cmake.exe`.
- `cogs fetch --target web` with stand-in tools (`tests/fetch.rs`) is not tested on Windows: the stand-in Python is a script, which cannot be a `python.exe`.
- Making a game (`src/new_game.rs`): the engine's script is assumed to take a `--out` folder with `\`, and a title with accents or quotes to reach Python as it was typed. `tests/new.rs` runs its stand-in script only on Linux and macOS.
- Playing a game (`src/play.rs`): the program that `dev/<name>.json` names, or `dist\<name>\<name>.exe` of an optimised build, is assumed to start from the game's folder, with its DLLs beside it. An exit code above 255, as after a crash, becomes 1.
- `cogs run --watch` (`src/play.rs`): the engine's `dev.py` is assumed to run in the environment `cogs` built in, and to stop the game and its watcher itself on Ctrl+C, which ends `cogs` at the same time.
- Opening the browser (`src/play.rs`): `rundll32 url.dll,FileProtocolHandler` is assumed to open an address that has `%20` and `?args=` in it in the default browser.
- Serving a page (`src/web_server.rs`): binding a port that another program listens on is assumed to fail, and Ctrl+C to free the port. `tests/run.rs` serves a page only on Linux and macOS.
- Updating (`src/update.rs`): the running `cogs.exe` is renamed to `cogs.old.exe`, which stays until the next update. `tests/update.rs` does it with a copy of the built program. A virus scanner that holds the new file open would make the rename fail.
- `install.ps1`: `tests/update.rs` runs it in Windows PowerShell with a stand-in release and `COGS_NO_PATH_CHANGE` set. Not tried: `irm | iex`, PowerShell 7, a real release over TLS, and adding the folder to `PATH`, which is assumed to keep the `%VARIABLES%` in it and to reach a terminal opened afterwards.
- `cogs cache clean` (`src/housekeeping.rs`) is assumed to remove read-only files, and to stop with an error when a program in the cache is running.
- The progress line in the old console: `\r` is assumed to go back to the start of the line.

## macOS

- `cogs --version` on an Intel Mac is assumed to say `macos-x64`. No CI job runs on one.
- Certificates (`src/download.rs`): the same as on Windows, with the keychain's check.
- The tools' programs (`src/tools.rs`) are assumed to be in the folders `cli.json` names, Python as `python3`, and `npm ci` to work with the cache's Node.
- Finding the compiler (`src/compiler.rs`): `xcrun --find clang` is assumed to fail when the command line tools are missing. It may also make macOS offer to install them.
- Building a game (`src/build.rs`): no native build has been made.
- Building with clang (`src/compiler.rs`) is assumed to need nothing in the environment.
- Playing a game (`src/play.rs`): the program that `dev/<name>.json` names, or `dist/<name>/<name>` of an optimised build, is assumed to start from the game's folder and its window to come to the front.
- `cogs run --watch` (`src/play.rs`): the same as on Windows.
- Opening the browser (`src/play.rs`): `open` is assumed to open the page's address in the default browser.
- Installing Emscripten (`src/emscripten.rs`): the SDK's installer downloads with the system's `curl`, which is assumed to be there and to use the proxy and certificate variables. `emsdk_env.sh` is assumed to work in the system's bash 3.2.
- Programs that were downloaded and unpacked are assumed to start with no question from Gatekeeper, since `cogs` does not mark them as downloaded.
- `install.sh` and `cogs self update`: `tests/update.rs` runs both with a stand-in release. Replacing a program that is running is assumed to leave the new one free to start, its signature being its own.

## Linux

- Opening the browser (`src/play.rs`): `xdg-open` has only been tried as a stand-in, as there was no display.

## CI

- The `end to end` jobs of `.github/workflows/ci.yml` have never run; only the Linux run has, and not on a runner. Assumed: on Linux, Playwright's Chromium installs and draws WebGPU on the runner, and the games build with nothing on `PATH` but the runner's own `bash`, `dirname`, `env`, `mv`, `sh`, `tar` and `xz`. On Windows and macOS, every tool in `cli.json` starts and `cogs` makes and builds a game natively, the first native build through `cogs`, whose `ctest` may open the game's window. On all three, `git archive` packs the engine beside this repository as it does here, and tools that `actions/cache` restored still work, with their links and executable bits.
- The same jobs on Windows: the build folder and the engine's `node_modules` in the runner's temporary folder are assumed to stay under 260 characters.
- `tests/install.rs`, `a_real_file_comes_through_the_proxy`: skipped on the runners, which have no proxy, so no test there downloads over TLS.
- `.github/workflows/release.yml` has never run, not even by hand. Assumed: the runners' `rustup` adds the targets it is asked for; `lipo` keeps the signature that the linker gave each half of the macOS program, without which it would not start on Apple silicon; the static C runtime links on Windows; three archives arrive with the names `install.sh` and `install.ps1` look for; and `gh release create` attaches them. Start it by hand before the first tag. `tools/build_release.py` has run on Linux only.
- GitHub's `releases/latest/download/` address is assumed to lead to the newest release of `cogs`, which holds while this repository releases nothing else.

## Resolved

By CI's jobs on `windows-latest` and `macos-latest`:

- The gate, `python tools/verify.py`, passes on Windows and on Apple silicon, and `rustup toolchain install` installs what `rust-toolchain.toml` names.
- Entry locks: a lock another process holds is waited for, and a killed process frees its lock (`tests/cache.rs`).
- `aws-lc-rs` builds with Visual Studio's C++ tools, and with the Xcode command line tools.
- A missing compiler is reported before anything is downloaded (`tests/build.rs`).
