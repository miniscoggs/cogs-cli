# cogs-cli

`cogs` is the command-line tool for games made with [Cogs](https://github.com/miniscoggs/cogs-engine). It makes a new game, downloads the engine version that game asks for and the tools that build it, then builds, tests and runs the game. All your games share one copy of each download.

It works on Windows and Linux on x64, and on macOS. The one thing you install yourself is your system's own compiler: Visual Studio's C++ tools on Windows, or the Xcode command line tools on macOS. On Linux a game is built for the web, which needs neither.

## Installing

On macOS and Linux:

```
curl -fsSL https://raw.githubusercontent.com/miniscoggs/cogs-cli/main/install.sh | sh
```

and on Windows, in PowerShell:

```
irm https://raw.githubusercontent.com/miniscoggs/cogs-cli/main/install.ps1 | iex
```

Each downloads the newest release, checks its SHA-256 and puts `cogs` in `.cogs/bin` in your home folder. The first prints the line that adds that folder to your `PATH`; the second adds it for you, unless `COGS_NO_PATH_CHANGE` is set. To remove `cogs` and everything it downloaded, delete `.cogs` and take the folder off your `PATH`.

New to Cogs? [Getting started](https://github.com/miniscoggs/cogs-engine/blob/main/docs/GETTING-STARTED.md) makes a game and changes it, step by step.

## Commands

`cogs help <command>` explains each one with all its options. All but `new`, `doctor`, `cache` and `self` work from any folder inside a game.

| Example | What it does |
| --- | --- |
| `cogs new my_game --title "My Game"` | Makes a small game in the folder `my_game`, with the newest engine version or the one `--engine` names |
| `cogs fetch --target web` | Downloads the engine and the tools the game needs without building it, eg before you go offline |
| `cogs build --profile release` | Builds the game into `build/` in its folder. The first build also builds the engine; later ones only what changed |
| `cogs test` | Builds the game and runs its tests |
| `cogs run -- --debug` | Builds the game and plays it. What follows `--` goes to the game, and `cogs` exits with the game's exit code |
| `cogs doctor` | Says what this computer has and what would stop a build |
| `cogs cache list` | Shows the downloaded engines and tools with their sizes |
| `cogs cache clean --engine 0.0.1` | Removes one engine version |
| `cogs self update` | Replaces `cogs` with its newest version; `--check` only says whether there is one |

- `--target` is `windows`, `macos` or `web`, by default the computer you are on, and `web` on Linux. The game's `engine.toml` must have a table for it. `--profile` is `debug`, the default, `diagnostic` or `release`.
- `cogs run --watch`, on Windows and macOS, updates the running game when you save a change to its source.
- `cogs run` serves a game built for web on 127.0.0.1, to this computer only, and opens it in your browser; `--no-open` only prints the address and Ctrl+C stops it. The port is 8640 when that is free, since a browser keeps a game's saves by address, or the one `--port` names. `--port` and `--no-open` are refused for any other target.
- Every command takes `--verbose`, `--quiet`, and `--engine-dir` to use an engine you have checked out. `cogs` writes nothing there itself, but a build runs `npm ci` in it when its packages are missing or out of date.
- The exit code is 0 when it worked, 1 when it failed and 2 for wrong usage.

## The cache

Everything `cogs` downloads is in `.cogs` in your home folder, or in the folder `COGS_HOME` names: the engine versions in `engines`, the tools in `tools`, the libraries the engine is built with in `deps`, and `cogs` itself in `bin`. The tools take about 0.7 GB, and Emscripten, which building for web needs, 1.6 GB more.

`cogs cache clean` removes one engine version with `--engine`, every tool with `--tools`, the libraries with `--deps`, or all of these with `--all`. Whatever a game still needs is downloaded again by its next build. Do not clean while a game is being built.

If `cogs` is killed outright while it is fetching, not stopped with Ctrl+C, the installer it had started, npm's or Emscripten's, can go on for a while. Wait for that to end before running `cogs` again.

## Environment variables

| Variable | What it does |
| --- | --- |
| `COGS_HOME` | The folder of the cache, in place of `.cogs` in your home folder. The install scripts read it too |
| `COGS_ENGINE_DIR` | An engine you have checked out, as `--engine-dir` |
| `COGS_ENGINE_URL` | Where engines are downloaded from: an address with `{version}` where the version goes |
| `COGS_ENGINE_RELEASES_URL` | Where `cogs new` looks for the newest engine: a list in the shape of GitHub's for a repository's releases |
| `COGS_CLI_RELEASES_URL` | Where `cogs self update` and the install scripts find releases of `cogs`. Under it are `latest/download/SHA256SUMS` and `download/v<version>/` with that release's files |
| `COGS_CLI_VERSION` | The version the install scripts install, in place of the newest |
| `COGS_NO_PATH_CHANGE` | When set, `install.ps1` leaves `PATH` alone |
| `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | The proxy to download through |
| `SSL_CERT_FILE` | A file of certificates to trust, for a network that checks encrypted traffic |

## Not there yet

- A native Linux build of a game, and Android.
- A command that moves a game to a newer engine: change the version in its `engine.toml`.
- Signed programs, and packages for winget, Homebrew and the like.

## Building from source

Install Rust with [rustup](https://rustup.rs), which picks up the version in `rust-toolchain.toml`, and a C compiler, which one of the dependencies needs. Then `cargo build --release` leaves the program in `target/release`. `cogs self update` does not change such a copy.

## Working on it

Besides Rust and a C compiler it takes Python 3.11 or newer. Then:

```
cargo run -- --help         run it
python tools/verify.py      check formatting, lint, test and collect the licence notices; must pass
                                before every commit
python tools/verify.py --e2e    also lint the workflows, and make, build, test and play a game with an
                                engine's real tools, several minutes
```

`src/lib.rs` lists the modules, and each says at its top what it is for. `tests/fixtures/cli.json` is a copy of the engine's `cli.json`, the file that tells `cogs` about an engine version. With `cogs-engine` checked out beside this repository, a test fails when the two differ in shape. [TESTING.md](TESTING.md) explains the end-to-end run and says what has been tested where and what still needs a person. [docs/BRINGUP.md](docs/BRINGUP.md) lists what has not been tried on Windows or macOS.

### Releasing

`.github/workflows/release.yml` makes a release when a tag `v<version>` is pushed, or when it is started by hand on `main` with **Publish the release** ticked, which also makes the tag. The version must be the one in `Cargo.toml` and that of the newest section of `CHANGELOG.md`, which becomes the release's notes; `python tools/release_notes.py` checks both and prints them. Started by hand without the tick, the workflow builds everything and publishes nothing. `python tools/build_release.py` builds and packs the program for the system you are on; on Linux it is a static one, which takes the package `musl-tools`. It fails when something linked into the program has no licence text.

## Dependencies

| Crate | Why |
| --- | --- |
| `clap` | Reads the command line and writes the help |
| `flate2` | Decompresses `.tar.gz` archives |
| `rustls` | The TLS that `ureq` uses, with no OpenSSL to install. Named here to choose its cryptography, `aws-lc-rs`, and to recognise a certificate problem |
| `serde` | Turns the engine's `cli.json` and other JSON into Rust types, and what `cogs` keeps in the cache into JSON |
| `serde_json` | Reads and writes JSON |
| `sha2` | Works out the SHA-256 of a download |
| `tar` | Reads the files in a `.tar.gz` |
| `toml` | Reads a game's `engine.toml` |
| `ureq` | Downloads over HTTPS, through a proxy if there is one, and trusts the certificates the system trusts |
| `zip` | Reads `.zip` archives |

File locks, the home folder and everything else come from Rust's standard library.

## Contact

Questions and problems: cogs-engine@lewis-scoging.dev

## Licence

[MIT](LICENSE). The program also holds code by others: the crates above and those they need, Rust's standard library and, on Linux, musl. Each release's archive has their licences in `LICENSES.txt` and `LICENSES-rust-library.html`, which `python tools/licenses.py` makes.
