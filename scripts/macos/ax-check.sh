#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/choscorui-ax.XXXXXX")
trap 'rm -rf "$work"' EXIT
failures=0

cat >"$work/dump.applescript" <<'EOF'
on walk(e, depth)
  tell application "System Events"
    set r to ""
    set d to ""
    set t to ""
    try
      set r to role of e
    end try
    try
      set d to description of e
    end try
    try
      set t to title of e
    end try
    set out to r & "|" & d & "|" & t & linefeed
    if depth < 12 then
      try
        repeat with c in (UI elements of e)
          set out to out & my walk(c, depth + 1)
        end repeat
      end try
    end if
  end tell
  return out
end walk

on run argv
  set pid to (item 1 of argv) as integer
  set out to ""
  tell application "System Events"
    set p to first process whose unix id is pid
    repeat with w in windows of p
      set out to out & "AXWindow|" & (name of w) & linefeed
      repeat with c in (UI elements of w)
        set out to out & my walk(c, 1)
      end repeat
    end repeat
  end tell
  return out
end run
EOF

if ! osascript -e 'tell application "System Events" to get windows of (first process whose frontmost is true)' >/dev/null 2>&1; then
    echo "accessibility access is not granted to this terminal" >&2
    echo "allow it in System Settings → Privacy & Security → Accessibility" >&2
    exit 2
fi

dump() {
    "$@" >/dev/null 2>&1 &
    pid=$!
    tree=""
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        sleep 1
        tree=$(osascript "$work/dump.applescript" "$pid" 2>/dev/null || true)
        [ -n "$tree" ] && break
    done
    printf '%s\n' "$tree" >"$work/tree.txt"
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
}

expect() {
    if grep -Eq "$2" "$work/tree.txt"; then
        echo "ok   $1"
    else
        echo "FAIL $1 (no line matching /$2/)"
        failures=$((failures + 1))
    fi
}

cargo build --quiet --release -p choscorui-luau-ui --manifest-path "$root/Cargo.toml"
dump "$root/target/release/choscorui-run" --quit-after 120000 \
    "$root/crates/choscorui-luau-ui/examples/todos.luau"
expect "window title" '^AXWindow\|Todos'
expect "count" '^AXStaticText\|.*1 todos'
expect "text field" '^AXTextField\|.*New todo'
expect "button" '^AXButton\|.*Add'
expect "checkbox" '^AXCheckBox\|.*Try Luau'

if [ "$failures" = 0 ]; then
    echo "OK (0 failures)"
else
    echo "--- last tree ---"
    cat "$work/tree.txt"
    echo "FAILED ($failures failures)"
    exit 1
fi
