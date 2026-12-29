#!/system/bin/sh
# Run from a disposable ARM64 CLI directory prepared with tools/dev/webview.sh.
set -eu
export TMPDIR=$PWD HOME=$PWD
D=$(mktemp -d "$PWD/bitmap.XXXXXX")
trap 'rm -rf "$D"' EXIT
mkdir -p "$D/data/app" "$D/data/user/0/id.tinydroid.other/app_webview"
touch "$D/data/user/0/id.tinydroid.other/app_webview/marker"
cp bitmap.apk "$D/data/app/"
timeout 110 ./libtinydroid.so --sys "$PWD/image" --data "$D" --size 480x862 --dpi 160 --no-adb --no-stats --budget 300 \
    --open /data/app/bitmap.apk --script "wait 65000; shot $D/screen.png" > "$D/log" 2>&1
if ! grep -q 'Pixels: HTML rendered' "$D/log" || grep -Eq 'FATAL EXCEPTION|Crash\(|^exit [1-9]' "$D/log"; then
    grep -E 'Pixels:|Exception|Caused by:|Crash\(|WebViewFactory:|Error:|^exit ' "$D/log" | tail -15
    exit 1
fi
test -d "$D/data/user/0/id.tinydroid.bitmap/app_webview"
mv "$D/screen.png" bitmap.png
echo 'Offline ARM64 WebView: HTML color and foreign profile checks passed'
