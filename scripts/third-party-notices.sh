#!/usr/bin/env bash
set -eu

cd "$(dirname "$0")/.."
packages=$(cargo tree -p choscorui-cli -e normal,build --target all --prefix none --locked |
    sed -E 's/^([^ ]+) v([^ ]+).*/\1 \2/' | sort -u)
folders=$(cargo metadata --locked --format-version 1 | jq -r '
    .packages[] | select(.source != null) |
    "\(.name) \(.version)\t\(.license // "no license field")\t\(.manifest_path | gsub("\\\\"; "/") | rtrimstr("/Cargo.toml"))"' |
    tr -d '\r')

cat crates/choscorui-core/THIRD-PARTY-NOTICES.txt
while IFS=$'\t' read -r package license folder; do
    grep -qxF "$package" <<<"$packages" || continue
    printf '\n%s\n%s (%s)\n' ------------------------------------------------------------ \
        "$package" "$license"
    find "$folder" -maxdepth 3 -type f \
        \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' \) | sort |
        while IFS= read -r file; do
            printf '\n%s:\n\n' "${file#"$folder"/}"
            tr -d '\r' <"$file"
        done
done <<<"$folders"
