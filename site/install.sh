#!/bin/sh
# Installs FlutterLink for the current user on macOS or Linux, or updates it:
#
#   curl -fsSL https://debudebuye.github.io/flutterlink/install.sh | sh
#
# It downloads the latest release from GitHub, compares its checksum, copies the
# program to ~/.local/bin and adds that folder to your PATH in your shell's startup
# file. It needs no sudo. Set FLUTTERLINK_INSTALL_DIR to use another folder.

set -eu

fail() {
    echo "error: $1" >&2
    exit 1
}

download() {
    if command -v curl >/dev/null 2>&1; then
        curl --fail --silent --show-error --location --proto '=https' --output "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1"
    else
        fail "install curl or wget first"
    fi
}

checksum() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

# Adds a line to a startup file once.
add_line() {
    if [ -f "$1" ] && grep -qxF "$2" "$1"; then
        return
    fi
    mkdir -p "$(dirname "$1")"
    printf '\n# FlutterLink\n%s\n' "$2" >>"$1"
    echo "Added $dir to your PATH in $1"
}

# Everything is in a function, so that half a download does nothing.
main() {
    system="$(uname -s) $(uname -m)"
    case "$system" in
        Darwin\ *) name=flutterlink-macos ;;
        Linux\ x86_64 | Linux\ amd64) name=flutterlink-linux-x64 ;;
        *) fail "there is no download for $system. Build it from source: https://github.com/debudebuye/flutterlink#build-from-source" ;;
    esac
    release=https://github.com/debudebuye/flutterlink/releases/latest/download

    [ -n "${HOME:-}" ] || fail "HOME is not set"
    dir=${FLUTTERLINK_INSTALL_DIR:-$HOME/.local/bin}
    case "$dir" in
        *[\"\$\`\\:]*) fail "FLUTTERLINK_INSTALL_DIR has a character that does not work in PATH: $dir" ;;
        /*) ;;
        *) fail "FLUTTERLINK_INSTALL_DIR must be a full path: $dir" ;;
    esac

    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM

    echo "Downloading FlutterLink..."
    download "$release/$name.tar.gz" "$work/$name.tar.gz" || fail "could not download FlutterLink"
    download "$release/SHA256SUMS.txt" "$work/SHA256SUMS.txt" || fail "could not download the checksums"
    expected=$(awk -v file="$name.tar.gz" '{ sub(/^\*/, "", $2) } $2 == file { print $1 }' "$work/SHA256SUMS.txt")
    actual=$(checksum "$work/$name.tar.gz")
    if [ -z "$expected" ] || [ "$actual" != "$expected" ]; then
        fail "the download is damaged: its checksum does not match. Nothing was installed. Please try again"
    fi

    tar -xzf "$work/$name.tar.gz" -C "$work"
    version=$("$work/$name/flutterlink" --version) || fail "the downloaded program does not work on this computer"

    mkdir -p "$dir"
    # Copied beside the old program first, so the last step is a plain rename.
    cp "$work/$name/flutterlink" "$dir/.flutterlink.new"
    chmod 755 "$dir/.flutterlink.new"
    mv -f "$dir/.flutterlink.new" "$dir/flutterlink"
    echo "Installed $version in $dir"

    case ":$PATH:" in
        *":$dir:"*)
            found=$(command -v flutterlink || true)
            if [ "$found" != "$dir/flutterlink" ]; then
                echo "Another copy comes first in your PATH: $found. Delete it to use the new one."
            fi
            echo "Next, check your tools:"
            ;;
        *)
            line="export PATH=\"$dir:\$PATH\""
            now=$line
            case "$(basename "${SHELL:-sh}")" in
                zsh) add_line "${ZDOTDIR:-$HOME}/.zshrc" "$line" ;;
                bash)
                    # Terminal on macOS starts login shells, which do not read .bashrc.
                    if [ "$(uname -s)" = Darwin ]; then
                        add_line "$HOME/.bash_profile" "$line"
                    else
                        add_line "$HOME/.bashrc" "$line"
                    fi
                    ;;
                fish)
                    now="set -gx PATH \"$dir\" \$PATH"
                    add_line "${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/flutterlink.fish" "$now"
                    ;;
                *) echo "Add this line to your shell's startup file: $line" ;;
            esac
            echo "Open a new terminal, or run this to use FlutterLink in the current one:"
            echo "  $now"
            echo "Then check your tools:"
            ;;
    esac
    echo "  flutterlink doctor"
}

main
