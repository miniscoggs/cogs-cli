# Testing cogs

How to test `cogs`, and what has been tested where. [docs/BRINGUP.md](docs/BRINGUP.md) lists the assumptions behind what has not run yet.

## The gate

```
python tools/verify.py
```

It checks formatting, lints, runs every test that is quick and checks that everything linked into each system's program has its licence notices, in about a minute from nothing. It must pass before every commit. The tests use small stand-ins for the engine and its tools and a server on this computer, and never touch the cache in your home folder.

## The end-to-end run

```
python tools/verify.py --e2e         the gate, the workflow lint (on Linux) and the end-to-end run
python tools/verify.py --e2e-only    the end-to-end run alone
```

It uses a real engine with its real tools: what is **committed** in a checkout of [cogs-engine](https://github.com/miniscoggs/cogs-engine) beside this repository, or in the one `COGS_E2E_ENGINE_DIR` names. It needs git to pack that checkout as GitHub packs a release and, on Linux, Node with Playwright and its Chromium to play the game in. It starts with an empty cache, fills it with over 2 GB, takes five to ten minutes, and stops at the first thing that does not hold. Its last lines say how long each part took:

1. `cogs doctor` outside a game, then `cogs new first_game`.
2. In it `cogs fetch`, `cogs build`, `cogs test` and `cogs run`, whose page is played in a browser. A picture of it is left in `target/end_to_end_debug.png`.
3. A release build, played the same way: `target/end_to_end_release.png`.
4. A second game, made and built with no network.
5. The same engine under another version number: the first game changes to it and is built with no clean-up.
6. `cogs cache list`, then that engine is removed with `cogs cache clean` and fetched again by a build.
7. A build from an empty folder with no git, CMake, Ninja, Node or Python on `PATH`, nor anything else but `bash`, `dirname`, `env`, `mv`, `sh`, `tar` and `xz`. The tools in part 2 are fetched that way too.

Look at both pictures: each shows a whole yellow cog above the words `Taps: 0`, on black.

On Windows and macOS it builds for that system, and stops after `cogs test` in part 2, which starts the game for a few frames. A folder named in `COGS_E2E_DIR` is worked in instead of `target/`, and the tools and libraries that an earlier run downloaded there are used again.

## What has been tested where

- **Here** means that a test on Linux shows it: a file in `tests/`, or in `src/` where that is written, and the test's name, or a part of the end-to-end run.
- **CI** means that only a job of `.github/workflows/ci.yml` shows it, so it holds while that job is green. The gate runs in the jobs named after their system, eg `windows-latest`, and the end-to-end run in `end to end on windows-latest` and so on.
- **A person** means that nobody has seen it yet. [What waits for a person](#what-waits-for-a-person) says what to do.

| Command or behaviour | Where | Shown by |
| --- | --- | --- |
| `cogs --help`, `--version`, wrong usage exits with 2 | Here | `program.rs`: `help_lists_every_command`, `version_names_the_version_and_the_host`, `wrong_usage_exits_with_2` |
| Colours in the old Windows console and in Windows Terminal | A person | [5](#5-windows-by-hand) |
| A command finds the nearest `engine.toml` from a subfolder of the game | Here | `program.rs`: `the_nearest_game_is_the_one_used` |
| A command outside a game, or with a mistake in `engine.toml`, is refused | Here | `program.rs`: `a_folder_with_no_game_is_refused`, `a_bad_engine_version_is_refused_from_anywhere_in_the_game`; `src/project.rs`: `a_problem_names_the_key_and_the_reason`, `a_file_that_is_not_toml_is_refused_with_the_line` |
| `COGS_HOME` moves the cache | Here | `src/cache.rs`: `cogs_home_comes_before_the_users_home` |
| `cogs new` with a real engine | Here | end to end, part 1 |
| `cogs new` takes the newest released engine | Here | `new.rs`: `the_newest_engine_makes_the_game_with_its_own_script` |
| `cogs new` with no released engine asks for `--engine` | Here | `new.rs`: `without_a_released_version_one_must_be_named` |
| `cogs new --title`, `--engine`, `--path` | Here | `new.rs`: `the_title_the_version_and_the_folder_can_be_chosen` |
| `cogs new` refuses a bad name or a folder in use | Here | `new.rs`: `a_bad_name_or_a_folder_in_use_is_refused_before_anything_is_fetched` |
| `cogs new` passes on what the engine refuses | Here | `new.rs`: `what_the_engine_refuses_is_passed_on` |
| `cogs new` refuses an `--engine-dir` of another version than `--engine` | Here | `new.rs`: `a_named_engine_folder_must_hold_the_version_asked_for` |
| `cogs new` on Windows and macOS | CI | `end to end on windows-latest`, `end to end on macos-latest` |
| `cogs fetch`, with every tool downloaded from its real address | Here | end to end, part 2 |
| `cogs fetch` on Windows and macOS | CI | `end to end on windows-latest`, `end to end on macos-latest` |
| A second `cogs fetch` downloads nothing, and `--quiet` says nothing | Here | `fetch.rs`: `fetch_gets_the_engine_and_its_tools_once` |
| An engine that needs a newer `cogs`, or that this one cannot read, is refused | Here | `fetch.rs`: `an_engine_this_cogs_cannot_use_is_refused` |
| An engine with no tool for this computer is refused | Here | `fetch.rs`: `a_tool_with_nothing_for_this_computer_is_an_error` |
| A wrong SHA-256, a download cut off, a server that fails | Here | `install.rs`: `a_wrong_hash_is_refused_and_names_both`, `a_download_that_is_cut_off_is_tried_again_then_refused`, `a_server_error_that_passes_does_not_matter` |
| An address with nothing there, and no network | Here | `install.rs`: `a_missing_file_is_not_tried_again`, `only_a_missing_entry_needs_the_network` |
| A download address without TLS is refused, unless it is on this computer | Here | `src/download.rs`: `an_address_without_tls_must_be_on_this_computer` |
| A damaged archive is refused | Here | `install.rs`: `an_archive_that_is_cut_short_is_refused` |
| Unpacking refuses a path or a link that leads out of the folder | Here | `install.rs`: `a_path_out_of_the_folder_is_refused`, `a_link_out_of_the_folder_is_refused` |
| Unpacking refuses every link on Windows | CI | `windows-latest`, `install.rs`: `a_link_is_refused_on_windows` |
| What an interrupted install left is not used but replaced | Here | `install.rs`: `what_an_interrupted_install_left_is_replaced`; `cache.rs`: `an_entry_counts_only_once_it_is_marked_ready` |
| An engine or an Emscripten whose own installation fails does not stay | Here | `fetch.rs`: `an_engine_whose_packages_cannot_be_installed_does_not_stay`, `an_emscripten_that_cannot_be_installed_does_not_stay` |
| Downloading through a proxy that signs with its own certificate | Here | `install.rs`: `a_real_file_comes_through_the_proxy` |
| An engine downloaded from its release on GitHub | A person | [6](#6-the-first-real-releases) |
| `cogs build` and `cogs test` for web, debug | Here | end to end, part 2 |
| `cogs build --profile release` for web | Here | end to end, part 3 |
| `cogs build --profile diagnostic` | A person | [1](#1-a-game-window-on-windows), [2](#2-a-game-window-on-a-mac) |
| `cogs build` and `cogs test` for the system itself, debug | CI | `end to end on windows-latest`, `end to end on macos-latest` |
| `cogs build --profile release` for Windows and macOS | A person | [1](#1-a-game-window-on-windows), [2](#2-a-game-window-on-a-mac) |
| `cogs build --target web` on Windows and macOS | A person | [1](#1-a-game-window-on-windows), [2](#2-a-game-window-on-a-mac) |
| A target that the game has no table for, or that this system cannot build, is refused | Here | `build.rs`: `a_target_that_cannot_be_built_is_refused_before_anything_is_fetched` |
| A profile that the engine lacks is refused | Here | `build.rs`: `a_profile_the_engine_lacks_is_refused` |
| A build that fails exits with 1 and names the command, also with `--quiet` | Here | `build.rs`: `a_failure_gives_1_and_names_the_command` |
| `cogs build --verbose` | Here | `build.rs`: `verbose_says_what_is_run_and_with_which_variables` |
| `cogs build` fetches a tool that is missing | Here | `build.rs`: `a_missing_tool_is_fetched_and_said_to_be` |
| A second game downloads nothing | Here | end to end, part 4 |
| Another engine version needs no clean-up | Here | end to end, part 5; `build.rs`: `another_engine_or_a_moved_game_starts_the_build_folder_afresh` |
| A build after a failed configure starts afresh | Here | `build.rs`: `a_first_configure_that_failed_is_not_taken_for_a_change`, `going_back_after_a_failed_change_starts_afresh` |
| Only the cache's tools are used, and none need to be on `PATH`, for web | Here | end to end, part 7 |
| A missing compiler is reported before any download | CI | `windows-latest` and `macos-latest`, `build.rs`: `a_missing_compiler_is_reported_before_anything_is_fetched` |
| A Visual Studio with no Windows SDK is refused | Here | `src/compiler.rs`: `a_visual_studio_without_a_windows_sdk_is_refused`, with made-up variables |
| A computer that really has no compiler | A person | [4](#4-a-computer-with-no-compiler) |
| `cogs run` for web, debug and release, played in headless Chromium | Here | end to end, parts 2 and 3 |
| `cogs run` for web: `--no-open`, the game's arguments | Here | `run.rs`: `no_open_leaves_the_browser_alone`, `the_page_is_served_and_opened_with_the_games_arguments` |
| `cogs run --port` refuses a port that is in use | Here | `src/web_server.rs`: `a_port_in_use_is_refused_only_when_it_was_asked_for` |
| `cogs run` serves only the page's folder, and only at its own address | Here | `src/web_server.rs`: `nothing_outside_the_folder_is_served`, `only_a_page_at_the_servers_own_address_is_answered` |
| `cogs run` for web reports a build that left no page | Here | `run.rs`: `a_build_without_a_page_is_reported` |
| `cogs run` opens the browser by itself | A person | [3](#3-the-browser-opens-by-itself). `run.rs` uses a stand-in for the opener |
| `cogs run` in a window on Windows and macOS | A person | [1](#1-a-game-window-on-windows), [2](#2-a-game-window-on-a-mac) |
| `cogs run` ends with the game's exit code | Here | `src/play.rs`: `the_games_exit_code_is_passed_on`, with a stand-in for the game |
| `cogs run --watch` reloads the game after an edit | A person | [1](#1-a-game-window-on-windows), [2](#2-a-game-window-on-a-mac) |
| `cogs run` refuses options that do not go together | Here | `run.rs`: `options_that_do_not_go_together_are_refused_before_anything_is_fetched` |
| `cogs doctor` | Here | end to end, part 1; `fetch.rs`: `doctor_says_what_is_here_and_what_can_be_fetched`, `doctor_fails_when_a_build_would` |
| `cogs doctor` finds Visual Studio and Xcode's tools | CI | `end to end on windows-latest`, `end to end on macos-latest` |
| `cogs cache list`, `cogs cache clean --engine` | Here | end to end, part 6; `housekeeping.rs`: `the_list_has_each_entry_with_its_size_and_the_total`, `only_the_named_engine_is_removed` |
| `cogs cache clean --tools`, `--deps`, `--all` | Here | `housekeeping.rs`: `the_tools_are_removed_with_what_is_unfinished_of_them`, `the_libraries_are_removed_with_what_an_earlier_removal_left`, `everything_goes_but_cogs_itself_and_the_locks` |
| `cogs cache` with an empty cache, and `cogs cache clean` with no option | Here | `housekeeping.rs`: `an_empty_cache_can_be_listed_and_cleaned`, `clean_with_no_option_explains_them_and_removes_nothing` |
| `cogs cache clean` waits for a `cogs` that is using the entry | Here | `housekeeping.rs`: `clean_waits_for_the_entrys_lock` |
| Two `cogs` at once take turns | Here | `cache.rs`: `a_second_process_waits_for_the_lock`; `install.rs`: `two_processes_can_install_the_same_entry_at_once` |
| A `cogs` that is killed holds up no other | Here | `cache.rs`: `a_process_that_is_killed_frees_its_lock` |
| `--engine-dir` uses an engine you have checked out and writes nothing there | Here | `fetch.rs`: `a_named_engine_folder_is_used_and_left_alone` |
| `cogs self update`, `--check`, with a stand-in release | Here | `update.rs`: `the_newest_version_replaces_the_running_one`, `a_cogs_that_was_not_installed_only_checks` |
| `cogs self update` with nothing newer, a wrong SHA-256 or no release | Here | `update.rs`: `the_newest_version_updates_to_nothing`, `an_update_with_a_wrong_hash_changes_nothing`, `no_release_is_said_to_be_missing` |
| `cogs self update` on Windows and macOS, with a stand-in release | CI | `windows-latest` and `macos-latest`, `update.rs` |
| `cogs self update` with a real release | A person | [6](#6-the-first-real-releases) |
| `install.sh`, with a stand-in release | Here | `update.rs`: `the_install_script_installs_the_newest_version_over_another`, `the_install_script_refuses_a_wrong_hash` |
| `install.sh` installs the version `COGS_CLI_VERSION` names | Here | `update.rs`: `the_install_script_installs_the_version_asked_for` |
| `install.ps1` on Windows and `install.sh` on macOS, with a stand-in release | CI | `windows-latest` and `macos-latest`, the same tests |
| `install.ps1` in PowerShell and `install.sh` on a Mac, as a user starts them | A person | [6](#6-the-first-real-releases) |
| A path with spaces, and a long path on Windows | A person | [5](#5-windows-by-hand) |
| An Intel Mac | A person | [2](#2-a-game-window-on-a-mac), on one |

## What waits for a person

Build `cogs` with `cargo build --release` and use `target/release/cogs`, until there is a release to install. Until the engine has one too, set `COGS_ENGINE_DIR` to a checkout of it. A line that has been checked moves to **Resolved** in [docs/BRINGUP.md](docs/BRINGUP.md), and its row in the table above changes.

### 1. A game window on Windows

In a plain PowerShell, not a Visual Studio prompt:

1. `cogs new my_game`, `cd my_game`, `cogs run`. A window opens in front with a yellow cog above `Taps: 0`. A click and Space each add one. Closing the window ends `cogs`, and `$LASTEXITCODE` is 0.
2. `cogs run --watch`. With the game open, change `Taps:` to `Clicks:` in `src/view/play.ts` and save. The words change in the open window within a few seconds. Ctrl+C in the terminal closes the game, and Task Manager shows no `node.exe` or `python.exe` left from it.
3. `cogs run --profile release` and `cogs run --profile diagnostic` show the same game.
4. `cogs test --target web`, then `cogs run --target web`. Both work, and the game shows in the browser.

### 2. A game window on a Mac

The same four steps in Terminal, with `echo $?` for the exit code and Activity Monitor for what is left running. Also check that macOS asks nothing about programs from the internet when the tools in `~/.cogs/tools` start.

### 3. The browser opens by itself

`cogs run --target web`, on Windows, on a Mac and on a Linux desktop. The default browser opens the game at an address that starts with `http://127.0.0.1:8640/`, and the terminal prints the same address. Ctrl+C stops `cogs`, the browser stays open, and reloading the page fails. Then `cogs run --target web -- --frames 120 --exit`: the game stops by itself after about two seconds.

### 4. A computer with no compiler

- On Windows without Visual Studio, in a game's folder: `cogs doctor` has a `PROBLEM` line for the compiler and exits with 1. `cogs build` says how to install Visual Studio's Build Tools and downloads nothing. After installing them as it says, `cogs build` works in the same terminal.
- On a Mac without the command line tools: the same, with `xcode-select --install`. Note whether macOS offers by itself to install them.
- On both, with no compiler, `cogs build --target web` works.

### 5. Windows by hand

- **A path with spaces.** `cogs new my_game --path "C:\My Games\my game"`, then in that folder `cogs test` and `cogs run`. Then the same with `COGS_HOME` set to `C:\My Cache\cogs`, for `--target web` too. Everything works as in a plain folder.
- **A long path.** Make a game in a folder whose path has about 150 characters, on a Windows without long paths turned on, and run `cogs build`. It works, or it fails with a message that makes the length of the path clear. Write down which, and at what length.
- **The consoles.** `cogs --help` and `cogs build --target toaster` in Windows Terminal and in the old console (`conhost.exe`): colours show as colours, not as codes such as `[1m`. During a download one line counts up in place.

### 6. The first real releases

Once both repositories have a release, with `COGS_ENGINE_DIR` unset:

- **Windows.** In Windows PowerShell and again in PowerShell 7, run the `irm ... | iex` line of the [README](README.md#installing). It says which version it installed and that it changed `PATH`. In a new terminal `cogs --version` works, and every folder that was on `PATH` before still is.
- **A Mac**, and Linux: the `curl ... | sh` line. It prints a line to add to the shell's file; with that added, `cogs --version` works in a new terminal.
- **An engine from GitHub.** `cogs new my_game` names the newest engine version, and `cogs run` in it downloads that and plays the game.
- **An update.** Install an older version by setting `COGS_CLI_VERSION`. `cogs self update --check` names the newer one and changes nothing. `cogs self update` installs it, `cogs --version` shows it, and a second `cogs self update` says there is nothing to update. This needs a second release.
