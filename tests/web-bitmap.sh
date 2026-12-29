#!/system/bin/sh
# Run from a disposable ARM64 CLI directory prepared with tools/dev/webview.sh.
set -eu
export TMPDIR=$PWD HOME=$PWD
# On a device, check the actual system-selected monolithic APK, not its guest name alone.
check_provider() {
    current=$(dumpsys webviewupdate | sed -n 's/^ *Current WebView package (name, version): (com.android.webview, \([0-9.]*\))$/\1/p')
    test -n "$current" || exit 1
    test "$(pm list packages -s com.android.webview | grep -Fx package:com.android.webview)" = package:com.android.webview || exit 1
    apk=$(pm path com.android.webview | sed -n 's/^package://p')
    test -f "$apk" || exit 1
    cmp "$apk" image/system/framework/webview.apk || exit 1
}
case ${1:-fixture} in
    fixture) ;;
    system) check_provider; version=$current ;;
    *) exit 2 ;;
esac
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
if [ "${1:-fixture}" = system ]; then
    check_provider
    test "$current" = "$version"
    grep -Fq "WebViewFactory: Loading com.android.webview version $version (" "$D/log"
    echo "System WebView $version: identical APK and guest version"
fi
grep -E 'Pixels: (in-process|renderer handle present)$' "$D/log"
mv "$D/screen.png" bitmap.png
echo 'Offline ARM64 WebView: HTML color and foreign profile checks passed'
