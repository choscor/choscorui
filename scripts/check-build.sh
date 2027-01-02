#!/usr/bin/env bash
set -eu

program=${1:?usage: check-build.sh <choscorui program>}
root=$(cd "$(dirname "$0")/.." && pwd)
id=com.choscor.build-proof
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT

fail() {
    echo "check-build: $1" >&2
    exit 1
}

case $(uname -s) in
    Darwin)
        data="$HOME/Library/Application Support/$id"
        app="Build Proof.app"
        ;;
    Linux)
        data="${XDG_DATA_HOME:-$HOME/.local/share}/$id"
        app="Build Proof"
        ;;
    *)
        data="$(cygpath "$APPDATA")/$id"
        app="Build Proof"
        ;;
esac

launch() {
    case $(uname -s) in
        Darwin) open -W -n "$1" ;;
        Linux) "$1/Build Proof" ;;
        *) "$1/Build Proof.exe" ;;
    esac
}

cp -R "$root/crates/choscorui-cli/tests/apps/proof" "$work/source"
"$program" build "$work/source"
mkdir "$work/elsewhere"
mv "$work/source/build/$app" "$work/elsewhere/"
rm -rf "${work:?}/source"
if [ "$(uname -s)" = Darwin ]; then
    codesign --verify --deep --strict "$work/elsewhere/$app"
    plutil -lint "$work/elsewhere/$app/Contents/Info.plist"
fi

rm -rf "${data:?}"
cd "$work/elsewhere"
launch "$work/elsewhere/$app" &
running=$!
for _ in $(seq 60); do
    kill -0 "$running" 2>/dev/null || break
    sleep 1
done
if kill -0 "$running" 2>/dev/null; then
    kill "$running"
    fail "the app did not quit"
fi
wait "$running" || fail "the app failed"
[ -f "$data/proof.json" ] || fail "the app wrote no proof"

proof=$(cat "$data/proof.json")
rm -rf "${data:?}"
echo "$proof"
for expected in '"greeting":"made by choscorui build"' "\"identifier\":\"$id\"" \
    '"name":"Build Proof"' '"version":"1.2.3"'; do
    case $proof in
        *"$expected"*) ;;
        *) fail "the proof has no $expected" ;;
    esac
done
case $proof in
    *'"problem"'*) fail "the app did not show its picture" ;;
esac
