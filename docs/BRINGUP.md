# Bring-up checklist

Code that was written on Linux with no display and has not run on Windows or macOS yet. Each line is one assumption to check there first. Once a line has been checked, move it to Resolved with its result.

## Windows

- The cache's default folder (`src/cache.rs`): `std::env::home_dir()` is assumed to give `%USERPROFILE%`, so the cache is `%USERPROFILE%\.cogs`.
- `cogs --help` and errors in the old console and in Windows Terminal: colours are assumed to show as colours, not as codes.
- Certificates (`src/download.rs`): a certificate that Windows does not know is assumed to be reported as rustls's `InvalidCertificate` or `General`. Only then is the file `SSL_CERT_FILE` names tried.
- Unpacking (`src/unpack.rs`): the Emscripten SDK's archive is assumed to hold no links on Windows, so refusing them stops nothing. Paths inside the cache are assumed to stay short enough for a system without long paths; whether the runner has them turned on was not checked.
- Putting an entry in place (`src/cache.rs`, `put_in_place`): renaming a folder straight after unpacking it works on the runner (see Resolved). A virus scanner that still has one of its files open would make it fail.
- `file://` addresses are assumed to work as `file:///C:/folder`. `file://C:\folder` does, see `tests/install.rs`.
- The engine's packages (`src/engine.rs`): `npm ci` is assumed to stay within the length of path Windows allows, also in the cache's default folder of a user with a long name.
- Finding Visual Studio (`src/compiler.rs`): `vswhere.exe` is assumed to print `[]` when no Visual Studio has the C++ tools.
- Visual Studio's variables (`src/compiler.rs`): `vcvars64.bat` is assumed not to set `WindowsSdkDir` when there is no Windows SDK. The variables are kept in `visual-studio.json` in the cache until Visual Studio's version or folder changes, which assumes that a new Windows SDK alone does not make the kept ones wrong.
- In a Visual Studio prompt for x64 (`src/compiler.rs`): `VSCMD_ARG_TGT_ARCH` is assumed to be `x64`, and that prompt's own variables to be enough.
- Installing Emscripten (`src/emscripten.rs`): the SDK's installer is assumed to run with the cache's Python, `emsdk_env.bat` to put the SDK's folders in front of `PATH`, and both to work with a home folder whose name has spaces or accents. `emcc.py --version` is assumed to print the same line as on Linux.
- Building a game (`src/build.rs`): only the debug profile has been built, see Resolved. `--profile diagnostic` and `--profile release` are assumed to build too.
- A new version of Visual Studio's compiler (`src/build.rs`): it is assumed to change `VCToolsInstallDir`, which starts the build folder afresh. In a Visual Studio prompt that variable is not looked at.
- `cogs build` and `cogs test` with a stand-in CMake (`tests/build.rs`) are not tested on Windows: a script cannot be a `cmake.exe`.
- `cogs fetch --target web` with stand-in tools (`tests/fetch.rs`) is not tested on Windows: the stand-in Python is a script, which cannot be a `python.exe`.
- Making a game (`src/new_game.rs`): a title with accents or quotes is assumed to reach Python as it was typed. `tests/new.rs` runs its stand-in script only on Linux and macOS.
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
- The programs that `cli.json` lists for an Intel Mac are assumed to be in the folders it names.
- Finding the compiler (`src/compiler.rs`): `xcrun --find clang` is assumed to fail when the command line tools are missing. It may also make macOS offer to install them.
- Building a game (`src/build.rs`): the same as on Windows, only the debug profile has been built.
- Playing a game (`src/play.rs`): the program that `dev/<name>.json` names, or `dist/<name>/<name>` of an optimised build, is assumed to start from the game's folder and its window to come to the front.
- `cogs run --watch` (`src/play.rs`): the same as on Windows.
- Opening the browser (`src/play.rs`): `open` is assumed to open the page's address in the default browser.
- Installing Emscripten (`src/emscripten.rs`): the SDK's installer downloads with the system's `curl`, which is assumed to be there and to use the proxy and certificate variables. `emsdk_env.sh` is assumed to work in the system's bash 3.2.
- Programs that were downloaded and unpacked are assumed to start with no question from Gatekeeper on a person's Mac, as they do on the runner (see Resolved), since `cogs` does not mark them as downloaded.
- `install.sh` and `cogs self update`: `tests/update.rs` runs both with a stand-in release. Replacing a program that is running is assumed to leave the new one free to start, its signature being its own.

## Linux

- Opening the browser (`src/play.rs`): `xdg-open` has only been tried as a stand-in, as there was no display.

## CI

- The `end to end` jobs of `.github/workflows/ci.yml` have passed only with an empty cache. Tools that `actions/cache` restored are assumed to work still, with their links and executable bits.
- `tests/install.rs`, `a_real_file_comes_through_the_proxy`: skipped on the runners, which have no proxy. The end-to-end jobs download over TLS there, but not through a proxy.
- `.github/workflows/release.yml` has made a release only when started by hand (see Resolved), not from a pushed tag. The macOS program's half for Intel has not been started.
- `release.yml` waits for all of `ci.yml`, the `end to end` jobs included, and those build `cogs-engine` at its `main`. So a broken engine `main`, or a macOS job that gets no machine, holds up a release of `cogs`. Nothing is published until every job has passed. Once the cause is gone, run the failed jobs again from the run's page on GitHub: they check out the engine's `main` anew.
- GitHub's `releases/latest/download/` address is assumed to lead to the newest release of `cogs`, which holds while this repository releases nothing else.

## Resolved

By CI's jobs on `windows-latest` and `macos-latest`:

- The gate, `python tools/verify.py`, passes on Windows and on Apple silicon, and `rustup toolchain install` installs what `rust-toolchain.toml` names.
- Entry locks: a lock another process holds is waited for, and a killed process frees its lock (`tests/cache.rs`).
- `aws-lc-rs` builds with Visual Studio's C++ tools, and with the Xcode command line tools.
- A missing compiler is reported before anything is downloaded (`tests/build.rs`).
- The `end to end` jobs pass on `ubuntu-latest`, `windows-latest` and `macos-latest` (Apple silicon), each from an empty cache. `git archive` packs the engine beside this repository on all three.
- On Linux, Playwright's Chromium installs and draws the game with WebGPU on the runner, for debug and release, and a game builds with nothing on `PATH` but `bash`, `dirname`, `env`, `mv`, `sh`, `tar` and `xz`.
- Downloads over TLS: the system's own certificate check accepts the hosts of the engine's packages and of Node, Python, CMake and Ninja on Windows and macOS.
- The archives of Node, Python, CMake and Ninja unpack on Windows and on Apple silicon, are renamed into place, and hold `cmake`, `ctest`, `ninja`, `node`, `npm` and `python` in the folders `cli.json` names. Each of them starts.
- `npm ci` installs the engine's packages with the cache's Node on both, through `npm.cmd` on Windows.
- `cogs doctor` finds Visual Studio 18 with `vswhere.exe` in its usual folder, and the clang of Xcode 26.6.
- `vcvars64.bat` sets `INCLUDE` and `WindowsSdkDir`, and `cmd /u` gives them as UTF-16 from a script in `C:\Program Files`, so the quotes survive a space.
- `cogs new`, `cogs build` and `cogs test` make, build and test the starter game natively in debug on both, outside a Visual Studio prompt on Windows and with nothing added to the environment on macOS. CMake takes the paths written with `/`, and the game opens and runs its smoke test under `ctest`.
- The build folder and the engine's `node_modules` in the Windows runner's temporary folder cause no error about the length of a path.
- `release.yml`, run by hand, builds all three archives with the names `install.sh` and `install.ps1` look for, each with its licence notices, and `SHA256SUMS` matches them. The Linux program is static, the Windows one asks for no Visual Studio runtime, and each starts on its runner, the macOS one on Apple silicon after `lipo` joined its halves.
- The picture of the release build that the Linux job uploads shows the whole cog above `Taps: 0`.
- `release.yml`, started by hand with **Publish the release** ticked, made version 0.1.0: the tag on the commit it built, the three archives and `SHA256SUMS`. On Linux `install.sh` installs it from GitHub, and `cogs self update --check` finds it as the newest.
