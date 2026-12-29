#!/bin/bash
# Prepare an unpacked, disposable Android 11 CLI image for tests/web-bitmap.sh.
# Inputs: AOSP external/chromium-webview 128.0.6613.88/arm64/webview.apk and
# frameworks/base android-11.0.0_r1 native/webview/plat_support/draw_fn.h.
set -eu
cd "$(dirname "$0")/../.."
. tools/dev/android-env.sh
W=$(realpath "$1"); I=$(realpath "$2")
test -d "$I/system/lib64" && test -d "$I/system/framework" || exit 2
(cd "$W"; sha256sum -c - <<'HASHES'
492c3d054e4123ae0c1e6f3541e5ab515633e1fb4006e33bf343749ef1b66ae2  webview.apk
bbbd514c06e9e9a1d3815d1c7f12fda5c8306d554120cb7ce03c408c7f648dfd  draw_fn.h
HASHES
)
"$ALAT/android-15/apksigner" verify --min-sdk-version 30 --max-sdk-version 30 "$W/webview.apk"
L=libwebviewchromium_plat_support.so
"${CC_aarch64_linux_android}++" -I"$W" -shared -fPIC -Wall -Werror -O2 -nostdlib++ -fno-exceptions -fno-rtti -Wl,-soname,$L tools/webview.cpp -o "$I/system/lib64/$L"
cp "$W/webview.apk" "$I/system/framework/webview.apk"
RELEASE=1 bash tests/apk.sh tests/web-bitmap "$I/../bitmap.apk"
