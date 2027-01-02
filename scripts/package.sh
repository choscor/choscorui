#!/usr/bin/env bash
set -eu

cd "$(dirname "$0")/.."
output=$PWD/target/package
work=$(mktemp -d)
package=$work/package
mkdir -p "$output" "$package"

compile() {
    cargo build --release --locked -p choscorui-cli "$@"
}

sign_for_macos() {
    if [ -z "${MACOS_CERTIFICATE:-}" ]; then
        echo "package: no certificate, so the program has an ad hoc signature"
        codesign --force --sign - "$1"
        return
    fi
    local keychain=$work/signing.keychain-db password
    password=$(openssl rand -hex 24)
    base64 --decode <<<"$MACOS_CERTIFICATE" >"$work/certificate.p12"
    security create-keychain -p "$password" "$keychain"
    security unlock-keychain -p "$password" "$keychain"
    security import "$work/certificate.p12" -k "$keychain" \
        -P "$MACOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
    security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
    security list-keychains -d user -s "$keychain" login.keychain-db
    codesign --force --options runtime --timestamp --keychain "$keychain" \
        --sign "$MACOS_IDENTITY" "$1"
    ditto -c -k "$1" "$work/notarize.zip"
    xcrun notarytool submit "$work/notarize.zip" --wait \
        --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD"
    security delete-keychain "$keychain"
}

sign_for_windows() {
    if [ -z "${WINDOWS_CERTIFICATE:-}" ]; then
        echo "package: no certificate, so the program has no signature"
        return
    fi
    local tool
    tool=$(find "/c/Program Files (x86)/Windows Kits/10/bin" -path '*/x64/signtool.exe' |
        sort -V | tail -1)
    base64 --decode <<<"$WINDOWS_CERTIFICATE" >"$work/certificate.pfx"
    MSYS2_ARG_CONV_EXCL='*' "$tool" sign /fd SHA256 /td SHA256 \
        /tr http://timestamp.digicert.com /f "$(cygpath -w "$work/certificate.pfx")" \
        /p "$WINDOWS_CERTIFICATE_PASSWORD" "$(cygpath -w "$1")"
}

case $(uname -s) in
    Darwin)
        export MACOSX_DEPLOYMENT_TARGET=15.0
        compile --target aarch64-apple-darwin --target x86_64-apple-darwin
        lipo -create -output "$package/choscorui" \
            target/{aarch64,x86_64}-apple-darwin/release/choscorui
        sign_for_macos "$package/choscorui"
        archive=choscorui-macos.tar.gz
        ;;
    Linux)
        compile
        cp target/release/choscorui "$package/"
        archive=choscorui-linux-$(uname -m).tar.gz
        ;;
    *)
        export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
        compile
        cp target/release/choscorui.exe "$package/"
        sign_for_windows "$package/choscorui.exe"
        archive=choscorui-windows-x86_64.zip
        ;;
esac

cp LICENSE-APACHE LICENSE-MIT "$package/"
scripts/third-party-notices.sh >"$package/THIRD-PARTY-NOTICES.txt"
case $archive in
    *.zip) (cd "$package" && 7z a -bso0 "$(cygpath -w "$work/$archive")" ./*) ;;
    *) tar -czf "$work/$archive" -C "$package" \
        choscorui LICENSE-APACHE LICENSE-MIT THIRD-PARTY-NOTICES.txt ;;
esac
mv -f "$work/$archive" "$output/$archive"
ls -l "$output/$archive"
