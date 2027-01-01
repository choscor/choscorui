#!/usr/bin/env bash
set -eu

cd "$(dirname "$0")/../.."
exclude=(
    --exclude choscorui-windows --exclude choscorui-macos
    --exclude choscorui-luau --exclude choscorui-luau-ui
)
session=scripts/linux/headless-session.sh

check() {
    scripts/check-docs.sh
    cargo run -p choscorui-tidy --locked
    cargo fmt --all --check
    cargo clippy --workspace "${exclude[@]}" --all-targets --locked -- -D warnings
    cargo +1.88 check --workspace "${exclude[@]}" --all-targets --locked
    cargo test --workspace "${exclude[@]}" --locked
}

smoke() {
    local backend=$1 painter=$2
    echo "== smoke: CHOSCORUI_BACKEND=$backend CHOSCORUI_PAINTER=$painter"
    export CHOSCORUI_BACKEND=$backend CHOSCORUI_PAINTER=$painter CHOSCORUI_RUN_LINUX_SMOKE=1
    $session cargo test -p choscorui-linux --test window_smoke --locked
    $session cargo test -p choscorui-linux --lib --locked wayland_session_
    $session cargo test -p choscorui-linux --test clipboard_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui-linux --test ime_smoke --locked -- --test-threads=1
    if [ "$backend" = x11 ]; then
        $session env XMODIFIERS=@im=none \
            cargo test -p choscorui-linux --test ime_smoke --locked -- --test-threads=1
    fi
    $session cargo test -p choscorui-linux --test lifetime_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui-linux --test modal_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui-linux --test menu_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui-linux --test atspi_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui-linux --test gallery_atspi_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui --test app_smoke --locked
    $session cargo test -p choscorui --lib --locked documents:: -- --test-threads=1
    $session cargo test -p choscorui --test chrome_smoke --locked
    $session env CHOSCORUI_DECORATIONS=client cargo test -p choscorui --test chrome_smoke --locked
    $session cargo test -p choscorui --test dialog_smoke --locked -- --test-threads=1
    $session cargo test -p choscorui --test errors_and_capabilities --locked
    $session cargo test -p choscorui --test display_lost_smoke --locked
    $session env CHOSCORUI_GALLERY_AUTOCLOSE_MS=1000 cargo run -p choscorui-gallery --locked
    unset CHOSCORUI_BACKEND CHOSCORUI_PAINTER CHOSCORUI_RUN_LINUX_SMOKE
}

native() {
    cargo build -p choscorui-gallery --locked
    for backend in wayland x11; do
        for painter in gles cairo; do
            smoke "$backend" "$painter"
        done
    done
    for backend in wayland x11; do
        CHOSCORUI_BACKEND=$backend CHOSCORUI_RUN_LINUX_SMOKE=1 \
            $session cargo test -p choscorui --test gles_parity_smoke --locked
    done
    env -u WAYLAND_DISPLAY -u DISPLAY CHOSCORUI_BACKEND=x11 \
        cargo test -p choscorui --test errors_and_capabilities --locked
    for backend in wayland x11; do
        echo "== autopilot: CHOSCORUI_BACKEND=$backend"
        CHOSCORUI_BACKEND=$backend $session env \
            CHOSCORUI_GALLERY_SETTINGS="$(mktemp -d)/gallery.txt" CHOSCORUI_GALLERY_AUTOPILOT=1 \
            cargo run -p choscorui-gallery --locked
        echo "== autopilot: CHOSCORUI_BACKEND=$backend CHOSCORUI_PAINTER=cairo"
        CHOSCORUI_BACKEND=$backend CHOSCORUI_PAINTER=cairo $session env \
            CHOSCORUI_GALLERY_SETTINGS="$(mktemp -d)/gallery.txt" CHOSCORUI_GALLERY_AUTOPILOT=1 \
            cargo run -p choscorui-gallery --locked
    done
    for backend in wayland x11; do
        echo "== Luau app: CHOSCORUI_BACKEND=$backend"
        CHOSCORUI_BACKEND=$backend $session cargo run -p choscorui-luau-ui --locked -- \
            --quit-after 2000 crates/choscorui-luau-ui/examples/todos.luau
    done
    cargo build --release -p choscorui-gallery -p choscorui-bench --locked
    for backend in wayland x11; do
        echo "== bench: CHOSCORUI_BACKEND=$backend"
        CHOSCORUI_BACKEND=$backend $session \
            target/release/choscorui-bench --check bench/budgets-linux.txt
    done
}

case "${1:-}" in
    check) check ;;
    native) native ;;
    *)
        echo "usage: $0 check|native" >&2
        exit 2
        ;;
esac
