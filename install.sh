#!/bin/sh
# Installs cogs on macOS and Linux:
#
#     curl -fsSL https://raw.githubusercontent.com/miniscoggs/cogs-cli/main/install.sh | sh
#
# Puts the newest release in ~/.cogs/bin, checked against the release's SHA256SUMS. Variables:
#
#     COGS_HOME               the folder to use in place of ~/.cogs; cogs itself reads it too
#     COGS_CLI_VERSION        the version to install in place of the newest, eg 0.1.0
#     COGS_CLI_RELEASES_URL   where the releases are, in place of GitHub

set -eu

fail() {
    echo "install.sh: $1" >&2
    exit 1
}

find_host() {
    case "$(uname -s) $(uname -m)" in
        "Linux x86_64") echo linux-x64 ;;
        "Darwin x86_64" | "Darwin arm64") echo macos-universal ;;
        MINGW* | MSYS* | CYGWIN*) fail "use install.ps1 on Windows" ;;
        *) fail "there is no cogs for $(uname -s) $(uname -m)" ;;
    esac
}

# download <address> <file>
download() {
    protocols="=https"
    case "$1" in
        http://127.0.0.1:*) protocols="=http" ;; # this computer, eg in a test
    esac
    if command -v curl > /dev/null; then
        curl --proto "$protocols" --fail --silent --show-error --location --retry 2 \
            --output "$2" "$1" || fail "cannot download $1"
    elif [ "$protocols" = "=https" ] && command -v wget > /dev/null; then
        wget --quiet --output-document "$2" "$1" || fail "cannot download $1"
    else
        fail "needs curl or wget to download with"
    fi
}

sha256_of() {
    if command -v sha256sum > /dev/null; then
        sha256sum "$1" | cut -d " " -f 1
    else
        shasum -a 256 "$1" | cut -d " " -f 1
    fi
}

# all of it in a function, so that a script that was cut off while downloading does nothing
main() {
    host=$(find_host)
    home=${COGS_HOME:-$HOME/.cogs}
    case "$home" in
        /*) ;;
        *) home=$PWD/$home ;;
    esac
    releases=${COGS_CLI_RELEASES_URL:-https://github.com/miniscoggs/cogs-cli/releases}
    releases=${releases%/}
    version=${COGS_CLI_VERSION:-}
    if [ -n "$version" ]; then
        sums_url=$releases/download/v$version/SHA256SUMS
    else
        sums_url=$releases/latest/download/SHA256SUMS
    fi

    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    trap 'exit 1' HUP INT TERM
    download "$sums_url" "$folder/SHA256SUMS"
    line=$(grep "  cogs-[0-9.]*-$host\.tar\.gz\$" "$folder/SHA256SUMS") ||
        fail "$sums_url lists no cogs for $host"
    expected=${line%% *}
    archive=${line##* }
    version=${archive#cogs-}
    version=${version%-"$host".tar.gz}

    echo "downloading cogs $version for $host"
    archive_url=$releases/download/v$version/$archive
    download "$archive_url" "$folder/$archive"
    actual=$(sha256_of "$folder/$archive")
    [ "$actual" = "$expected" ] ||
        fail "the SHA-256 of $archive_url is $actual, but it should be $expected. Nothing was installed"

    tar -xzf "$folder/$archive" -C "$folder"
    mkdir -p "$home/bin"
    # copied beside the old one, then renamed over it in one step
    cp "$folder/cogs-$version-$host/cogs" "$home/bin/cogs.new"
    chmod 755 "$home/bin/cogs.new"
    mv -f "$home/bin/cogs.new" "$home/bin/cogs"
    echo "installed cogs $version in $home/bin"

    case ":$PATH:" in
        *":$home/bin:"*) echo "Start with: cogs --help" ;;
        *)
            echo "To start it as cogs, add this line to the file your shell reads, eg ~/.zshrc or ~/.bashrc:"
            echo
            echo "    export PATH=\"$home/bin:\$PATH\""
            echo
            echo "Then open a new terminal and start with: cogs --help"
            ;;
    esac
}

main
