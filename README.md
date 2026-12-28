# cogs-cli

`cogs` is the command-line tool for games made with [Cogs](https://github.com/miniscoggs/cogs-engine). It makes a new game, downloads the engine version that game asks for and the tools that build it, then builds, tests and runs the game. All your games share one copy of each download, kept in `.cogs` in your home folder, or in the folder `COGS_HOME` names. The one thing you install yourself is your system's own compiler: Visual Studio's C++ tools on Windows, or the Xcode command line tools on macOS.

It is not finished, and nothing has been released. `cogs --help` shows every command, but only these do their work so far:

- `cogs new my_game` makes a small game in the folder `my_game`, with the newest engine version or the one `--engine` names. `--title` and `--path` choose its title and folder.
- `cogs fetch` downloads the engine a game asks for and its CMake, Ninja, Node and Python. With `--target web` it also installs Emscripten, about 1.6 GB on disk.
- `cogs build` fetches the same if it is missing, then builds the game into `build/` in its folder. `--target` chooses what it will run on and `--profile` how it is built, `debug`, `diagnostic` or `release`. The first build also builds the engine; later ones only what changed.
- `cogs test` builds the game and runs its tests.
- `cogs run` builds the game and plays it. What follows `--` goes to the game, eg `cogs run -- --debug`, and `cogs` exits with the game's exit code. On Windows and macOS `--watch` updates the running game when you save a change to its source. A game built for web is served on 127.0.0.1, to this computer only, and opened in your browser; `--no-open` only prints the address and Ctrl+C stops it. The port is 8640 when that is free, since a browser keeps a game's saves by address, or the one `--port` names.
- `cogs doctor` says what this computer has and what would stop a build, a missing compiler included.

To use an engine you have checked out, name its folder with `--engine-dir` or in `COGS_ENGINE_DIR`. `cogs` writes nothing there itself, but a build runs `npm ci` in it when its packages are missing or out of date. `COGS_ENGINE_URL` changes where engines are downloaded from: an address with `{version}` where the version goes. `COGS_ENGINE_RELEASES_URL` changes where `cogs new` looks for the newest version: a list in the shape of GitHub's for a repository's releases.

## Working on it

Install Rust with [rustup](https://rustup.rs), which picks up the version in `rust-toolchain.toml`, a C compiler, which one of the dependencies needs, and Python 3.11 or newer. Then:

```
cargo run -- --help         run it
python tools/verify.py      check formatting, lint and test; must pass before every commit
python tools/verify.py --e2e    also make, build, test and play a game with an engine's real tools, a few minutes
```

`src/lib.rs` lists the modules, and each says at its top what it is for. `tests/fixtures/cli.json` is a copy of the engine's `cli.json`, the file that tells `cogs` about an engine version. With `cogs-engine` checked out beside this repository, a test fails when the two differ in shape, and `--e2e` uses what is committed in that checkout, or in the one `COGS_E2E_ENGINE_DIR` names; it also needs git, and Node with Playwright and its Chromium to play the game in, of which it leaves a picture in `target/end_to_end.png`. [docs/BRINGUP.md](docs/BRINGUP.md) lists what has not been tried on Windows or macOS.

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

## Licence

[MIT](LICENSE)
