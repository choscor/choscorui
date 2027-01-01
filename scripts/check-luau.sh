#!/usr/bin/env bash
set -eu

crate=$(cd "$(dirname "$0")/../crates/choscorui-luau" && pwd)
cd "$crate"
analyze=${LUAU_ANALYZE:-luau-analyze}

"$analyze" luau/*.luau tests/types/accepted.luau

expected=$(grep -n 'rejected' tests/types/rejected.luau | cut -d: -f1)
reported=$("$analyze" tests/types/rejected.luau 2>&1 | sed -n 's/.*rejected\.luau(\([0-9]*\),.*TypeError.*/\1/p' | sort -nu || true)
if [ "$expected" != "$reported" ]; then
    printf 'check-luau: type errors expected on lines:\n%s\nreported on lines:\n%s\n' "$expected" "$reported" >&2
    exit 1
fi
