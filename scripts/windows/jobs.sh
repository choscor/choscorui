#!/usr/bin/env bash
set -eu

cd "$(dirname "$0")/../.."
packages=(-p choscorui-windows -p choscorui -p choscorui-gallery)

check() {
    cargo clippy "${packages[@]}" --all-targets --locked -- -D warnings
    cargo test "${packages[@]}" --locked --no-fail-fast
}

native() {
    export CHOSCORUI_RUN_WINDOWS_SMOKE=1
    cargo test -p choscorui-windows --lib --locked -- --test-threads=1
    cargo test -p choscorui-windows --test window_smoke --test clipboard_smoke --test services_smoke \
        --test accessibility_smoke --locked -- --test-threads=1
    cargo test -p choscorui --test app_smoke --locked
    cargo test -p choscorui --test errors_and_capabilities --locked
    cargo test -p choscorui --lib --locked documents:: -- --test-threads=1
    CHOSCORUI_GALLERY_AUTOCLOSE_MS=1000 cargo run -p choscorui-gallery --locked
    CHOSCORUI_GALLERY_SETTINGS="$(mktemp -d)/gallery.txt" CHOSCORUI_GALLERY_AUTOPILOT=1 \
        cargo run -p choscorui-gallery --locked
}

case "${1:-}" in
    check) check ;;
    native) native ;;
    *)
        echo "usage: $0 check|native" >&2
        exit 2
        ;;
esac
