# cogs-cli

`cogs` is the command-line tool for games made with [Cogs](https://github.com/miniscoggs/cogs-engine). It makes a new game, downloads the engine version that game asks for and the tools that build it, then builds, tests and runs the game. All your games share one copy of each download, kept in `.cogs` in your home folder, or in the folder `COGS_HOME` names. The one thing you install yourself is your system's own compiler: Visual Studio's C++ tools on Windows, or the Xcode command line tools on macOS.

It is not finished: `cogs --help` shows every command, but none of them does its work yet, and nothing has been released.

## Working on it

Install Rust with [rustup](https://rustup.rs), which picks up the version in `rust-toolchain.toml`, and Python 3.11 or newer. Then:

```
cargo run -- --help         run it
python tools/verify.py      check formatting, lint and test; must pass before every commit
```

`src/lib.rs` lists the modules, and each says at its top what it is for. `tests/fixtures/cli.json` is a copy of the engine's `cli.json`, the file that tells `cogs` about an engine version. With `cogs-engine` checked out beside this repository, a test fails when the two differ in shape. [docs/BRINGUP.md](docs/BRINGUP.md) lists what has not been tried on Windows or macOS.

## Dependencies

| Crate | Why |
| --- | --- |
| `clap` | Reads the command line and writes the help |
| `serde` | Turns the engine's `cli.json` into Rust types |
| `serde_json` | Reads JSON |
| `toml` | Reads a game's `engine.toml` |

File locks, the home folder and everything else come from Rust's standard library.

## Licence

[MIT](LICENSE)
