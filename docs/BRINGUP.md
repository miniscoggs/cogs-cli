# Bring-up checklist

Code that was written on Linux and has not run on Windows or macOS yet. Each line is one assumption to check first there. Once a line has been checked, move it to Resolved with its result.

## Windows

- The gate, `python tools/verify.py`: it has never run on Windows. CI's `windows-latest` job is its first run.
- Entry locks (`src/lock.rs`): `File::try_lock` is assumed to report a lock held by another process as "would block", and Windows to free the lock of a process that was killed as soon as it has ended. `tests/cache.rs` checks both.
- The cache's default folder (`src/cache.rs`): `std::env::home_dir()` is assumed to give `%USERPROFILE%`, so the cache is `%USERPROFILE%\.cogs`.
- `cogs --help` and errors in the old console and in Windows Terminal: colours are assumed to show as colours, not as codes.

## macOS

- The gate: it has never run on macOS. CI's `macos-latest` job is its first run, on Apple silicon only.
- `cogs --version` on an Intel Mac is assumed to say `macos-x64`. No CI job runs on one.

## CI

- `.github/workflows/ci.yml`: it has never run. `rustup toolchain install` without a name is assumed to install the version and the components in `rust-toolchain.toml` on all three runners.

## Resolved

Nothing yet.
