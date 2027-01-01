#!/usr/bin/env bash
set -eu

cd "$(dirname "$0")/../crates"
analyze=${LUAU_ANALYZE:-luau-analyze}

"$analyze" choscorui-luau/luau/*.luau choscorui-luau-ui/examples/*.luau choscorui-luau-ui/examples/*/*.luau

for crate in choscorui-luau choscorui-luau-ui; do
    types=$crate/tests/types
    "$analyze" "$types/accepted.luau"
    expected=$(grep -n 'rejected' "$types/rejected.luau" | cut -d: -f1)
    reported=$("$analyze" "$types/rejected.luau" 2>&1 | sed -n 's/.*rejected\.luau(\([0-9]*\),.*TypeError.*/\1/p' | sort -nu || true)
    if [ "$expected" != "$reported" ]; then
        printf 'check-luau: %s: type errors expected on lines:\n%s\nreported on lines:\n%s\n' "$crate" "$expected" "$reported" >&2
        exit 1
    fi
done
