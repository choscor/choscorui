#!/usr/bin/env bash
set -eu

if [ $# -eq 0 ]; then
    echo "usage: $0 COMMAND [ARGS...]" >&2
    exit 2
fi

if [ -z "${CHOSCORUI_IN_SESSION_BUS:-}" ]; then
    export CHOSCORUI_IN_SESSION_BUS=1
    exec dbus-run-session -- "$0" "$@"
fi

runtime=$(mktemp -d /tmp/choscorui-session.XXXXXX)
chmod 700 "$runtime"
export XDG_RUNTIME_DIR="$runtime"
pids=()
cleanup() {
    for pid in "${pids[@]}"; do
        kill "$pid" 2>/dev/null || true
    done
    wait 2>/dev/null || true
    rm -rf "$runtime"
}
trap cleanup EXIT

for registry in /usr/libexec/at-spi2-registryd /usr/lib/at-spi2-core/at-spi2-registryd; do
    if [ -x "$registry" ]; then
        "$registry" --use-gnome-session=false >/dev/null 2>&1 &
        pids+=($!)
        break
    fi
done

as_compositor=()
if [ "$(id -u)" = 0 ]; then
    chown nobody "$runtime"
    as_compositor=(setpriv --reuid=nobody --regid=nogroup --clear-groups)
fi
cat >"$runtime/sway.conf" <<'CONF'
output HEADLESS-1 resolution 1280x800 position 0 0
default_border none
for_window [app_id=".*"] floating enable
for_window [title=".*"] floating enable
CONF
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    WAYLAND_DISPLAY= DISPLAY= \
    "${as_compositor[@]}" sway --unsupported-gpu -c "$runtime/sway.conf" >"$runtime/sway.log" 2>&1 &
pids+=($!)

Xvfb :99 -screen 0 1280x800x24 +extension RANDR -nolisten tcp -noreset >"$runtime/xvfb.log" 2>&1 &
pids+=($!)

for _ in $(seq 100); do
    socket=$(find "$runtime" -maxdepth 1 -name 'wayland-*' ! -name '*.lock' -printf '%f\n' | head -n 1)
    if [ -n "$socket" ] && [ -e /tmp/.X11-unix/X99 ]; then
        break
    fi
    sleep 0.1
done
if [ -z "${socket:-}" ]; then
    echo "headless-session: sway did not start" >&2
    cat "$runtime/sway.log" >&2
    exit 1
fi
if [ ! -e /tmp/.X11-unix/X99 ]; then
    echo "headless-session: Xvfb did not start" >&2
    cat "$runtime/xvfb.log" >&2
    exit 1
fi

export WAYLAND_DISPLAY="$socket"
export DISPLAY=:99
SWAYSOCK=$(find "$runtime" -maxdepth 1 -name 'sway-ipc.*.sock' | head -n 1)
export SWAYSOCK

helper_src=$(cd "$(dirname "$0")/virtual-input" && pwd)
for protocol in virtual-keyboard-unstable-v1 wlr-virtual-pointer-unstable-v1 input-method-unstable-v2; do
    wayland-scanner client-header "$helper_src/$protocol.xml" "$runtime/$protocol-client-protocol.h"
    wayland-scanner private-code "$helper_src/$protocol.xml" "$runtime/$protocol-protocol.c"
done
cc -O1 -Wall -Werror -I"$runtime" -o "$runtime/virtual-input" \
    "$helper_src/virtual-input.c" "$runtime"/*-protocol.c \
    $(pkg-config --cflags --libs wayland-client xkbcommon)
export CHOSCORUI_VIRTUAL_INPUT="$runtime/virtual-input.fifo"
mkfifo "$CHOSCORUI_VIRTUAL_INPUT"
"$runtime/virtual-input" "$CHOSCORUI_VIRTUAL_INPUT" &
pids+=($!)
for _ in $(seq 50); do
    if swaymsg -t get_inputs 2>/dev/null | grep -q '"type": "keyboard"'; then
        break
    fi
    sleep 0.1
done
status=0
"$@" || status=$?
exit "$status"
