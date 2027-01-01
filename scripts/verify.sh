#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
verification="$root/verification"
work="$verification/target/verify"
tools=${CHOSCORUI_TOOLS:-${XDG_CACHE_HOME:-$HOME/.cache}/choscorui-verify}

tla_version=1.7.4
tla_sha256=936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
lean_version=4.37.1
lean_sha256=989267d989e6fa830df3106dc5fccddc97abf63e3ad9e19e697f47df62e5094c
kani_version=0.69.0

tlc_jar="$tools/tla2tools-$tla_version.jar"
tlc_safety_violation=12
tlc_liveness_violation=13

die() {
    echo "verify: $*" >&2
    exit 1
}

download() {
    curl --fail --silent --show-error --location --retry 3 --output "$3.part" "$1"
    echo "$2  $3.part" | shasum -a 256 -c - >/dev/null || die "the checksum of $1 is wrong"
    mv "$3.part" "$3"
}

need_tlc() {
    command -v java >/dev/null || die "install Java 11 or later for TLC"
    mkdir -p "$tools"
    [ -f "$tlc_jar" ] || download \
        "https://github.com/tlaplus/tlaplus/releases/download/v$tla_version/tla2tools.jar" \
        "$tla_sha256" "$tlc_jar"
}

need_lean() {
    local home="$tools/lean-$lean_version-linux"
    case $(lean --version 2>/dev/null || true) in
        *"version $lean_version,"*) return ;;
    esac
    if [ ! -d "$home" ]; then
        [ "$(uname -sm)" = "Linux x86_64" ] ||
            die "install Lean with elan: elan default leanprover/lean4:v$lean_version"
        mkdir -p "$tools"
        download \
            "https://github.com/leanprover/lean4/releases/download/v$lean_version/lean-$lean_version-linux.zip" \
            "$lean_sha256" "$tools/lean.zip"
        rm -rf "$tools/unpacked"
        unzip -q "$tools/lean.zip" -d "$tools/unpacked"
        mv "$tools/unpacked/lean-$lean_version-linux" "$home"
        rm -rf "$tools/unpacked" "$tools/lean.zip"
    fi
    PATH="$home/bin:$PATH"
}

need_kani() {
    case $(cargo kani --version 2>/dev/null || true) in
        *"Verifier $kani_version "*) ;;
        *) die "install Kani: cargo install --locked kani-verifier --version $kani_version && cargo kani setup" ;;
    esac
}

tlc() {
    local config=$1 log="$work/$1.log"
    local states="$work/$1.states"
    rm -rf "$states"
    mkdir -p "$states/tmp"
    (cd "$verification/tla" && java -XX:+UseParallelGC "-Djava.io.tmpdir=$states/tmp" -cp "$tlc_jar" tlc2.TLC \
        -workers 2 -metadir "$states" -config "$config.cfg" "${config%%.*}.tla") >"$log" 2>&1
}

holds() {
    tlc "$1" || {
        tail -n 60 "$work/$1.log" >&2
        die "the model $1 does not hold"
    }
    echo "holds: $1 ($(sed -n 's/.* \([0-9]*\) distinct states found.*/\1/p' "$work/$1.log" | tail -n 1) states)"
}

breaks() {
    local status=0
    tlc "$1" || status=$?
    case $status in
        "$tlc_safety_violation" | "$tlc_liveness_violation") echo "fails as it must: $1" ;;
        *)
            tail -n 60 "$work/$1.log" >&2
            die "the broken model $1 ended with $status, not with a violation"
            ;;
    esac
}

write_tlc_traces() {
    holds "$1.trace" >/dev/null
    sed -n 's/^"TRACE \(.*\)"$/\1/p' "$work/$1.trace.log" >"$work/$2"
}

compile_lean_model() {
    mkdir -p "$work/lean"
    (cd "$verification/lean" && lean -o "$work/lean/UndoHistory.olean" UndoHistory.lean)
}

write_lean_traces() {
    compile_lean_model
    (cd "$verification/lean" && LEAN_PATH="$work/lean" lean --run UndoTraces.lean 5) \
        >"$work/undo_history.txt"
}

together() {
    local job jobs="" failed=0
    for job in "$@"; do
        $job &
        jobs="$jobs $!"
    done
    for job in $jobs; do
        wait "$job" || failed=1
    done
    [ "$failed" = 0 ]
}

models() {
    need_tlc
    mkdir -p "$work"
    together "holds FramePacing" "holds ReactiveFlush"
    together "breaks FramePacing.broken" "breaks ReactiveFlush.broken-panic" \
        "breaks ReactiveFlush.broken-removal"
}

proofs() {
    need_lean
    mkdir -p "$work"
    compile_lean_model
    local report
    report=$(cd "$verification/lean" &&
        LEAN_PATH="$work/lean" lean -DwarningAsError=true UndoProofs.lean) ||
        die "a proof does not check: $report"
    local extra
    extra=$(echo "$report" | tr -d '\n' | grep -oE '\[[^]]*\]' | tr -d '[] ' | tr ',' '\n' |
        grep -vxE 'propext|Classical\.choice|Quot\.sound' || true)
    [ -z "$extra" ] || die "a proof depends on $extra"
    echo "$report" | sed -n "s/^'\([^']*\)' .*/proved: \1/p"
}

replay() {
    need_tlc
    need_lean
    mkdir -p "$work"
    together "write_tlc_traces FramePacing frame_pacing.txt" \
        "write_tlc_traces ReactiveFlush reactive_flush.txt" write_lean_traces
    cd "$verification"
    cargo fmt --check
    cargo clippy --all-targets --locked -- -D warnings
    CHOSCORUI_TRACES="$work" cargo test --release --locked
}

kani() {
    need_kani
    cd "$verification"
    cargo kani --default-unwind 3 --jobs --output-format terse
}

[ "$#" -gt 0 ] || set -- models proofs replay kani
for step in "$@"; do
    case $step in
        models | proofs | replay | kani) ;;
        *) die "usage: scripts/verify.sh [models] [proofs] [replay] [kani]" ;;
    esac
done
for step in "$@"; do
    echo "== $step"
    ("$step")
done
