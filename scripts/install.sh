#!/bin/sh
set -eu

fail() {
    echo "choscorui: $1" >&2
    exit 1
}

checksum() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

add_to_path() {
    case ":$PATH:" in
        *":$HOME/.local/bin:"*) return ;;
    esac
    line='export PATH="$HOME/.local/bin:$PATH"'
    case ${SHELL:-} in
        */zsh) profile=${ZDOTDIR:-$HOME}/.zshrc ;;
        */bash)
            profile=$HOME/.bashrc
            [ "$(uname -s)" != Darwin ] || profile=$HOME/.bash_profile
            ;;
        *)
            echo "Add $HOME/.local/bin to your PATH."
            return
            ;;
    esac
    if ! grep -qsF "$line" "$profile"; then
        printf '\n%s\n' "$line" >>"$profile"
        echo "Added ~/.local/bin to your PATH in $profile."
    fi
    echo "Open a new terminal to use the command."
}

install() {
    release=${CHOSCORUI_RELEASE:-https://github.com/choscor/choscorui/releases/latest/download}
    case $(uname -s)-$(uname -m) in
        Darwin-*) archive=choscorui-macos.tar.gz ;;
        Linux-x86_64) archive=choscorui-linux-x86_64.tar.gz ;;
        Linux-aarch64 | Linux-arm64) archive=choscorui-linux-aarch64.tar.gz ;;
        *) fail "there is no download for $(uname -s) on $(uname -m)" ;;
    esac

    work=$(mktemp -d)
    trap 'rm -rf "${work:?}"' EXIT
    echo "Downloading $archive"
    curl -fsSL "$release/$archive" -o "$work/$archive" || fail "the download failed"
    curl -fsSL "$release/SHA256SUMS" -o "$work/SHA256SUMS" || fail "the download failed"
    expected=$(awk -v name="$archive" '$2 == name { print $1 }' "$work/SHA256SUMS")
    [ -n "$expected" ] || fail "$archive has no checksum"
    [ "$(checksum "$work/$archive")" = "$expected" ] || fail "$archive has an incorrect checksum"

    tar -xzf "$work/$archive" -C "$work" choscorui
    version=$("$work/choscorui" --version) || fail "the program does not run on this computer"
    mkdir -p "$HOME/.local/bin"
    mv -f "$work/choscorui" "$HOME/.local/bin/choscorui"
    echo "Installed $version in ~/.local/bin."
    add_to_path
}

install
