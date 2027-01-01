#!/usr/bin/env bash
set -eu

cd "$(dirname "$0")/.."
tag=${1:?usage: check-release-tag.sh vX.Y.Z}
version=${tag#v}
status=0

if ! [[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
    echo "check-release-tag: $tag is not vX.Y.Z" >&2
    exit 1
fi

if ! git merge-base --is-ancestor "$tag^{commit}" origin/main; then
    echo "check-release-tag: $tag is not on main" >&2
    status=1
fi

crates=$(cargo metadata --no-deps --locked --format-version 1 |
    jq -r '.packages[] | select(.publish != []) | "\(.name) \(.version)"')
while read -r name actual; do
    if [ "$actual" != "$version" ]; then
        echo "check-release-tag: $name is $actual, the tag is $version" >&2
        status=1
    fi
done <<<"$crates"
exit "$status"
