#!/system/bin/sh
# Run with sh in a clean ARM64 CLI directory containing libtinydroid.so and the unpacked Nik image/.
set -eu
export TMPDIR=$PWD HOME=$PWD
D=$(mktemp -d "$PWD/gsf.XXXXXX")
trap 'rm -rf "$D"' EXIT
# No network, credentials or existing app data. GMS must reach the real GSF database in another realm.
timeout 90 ./libtinydroid.so --sys "$PWD/image" --data "$D" --no-adb --no-stats --budget 200 \
    --open '/system/app/PrebuiltGmsCore.apk intent:#Intent;action=android.settings.ADD_ACCOUNT_SETTINGS;package=com.google.android.gms;end' \
    --script 'wait 35000; mem' > "$D/log" 2>&1
grep -q 'process com.google.process.gservices .* begins' "$D/log"
grep -q 'GservicesProvider:' "$D/log"
if grep -Eq '(Failed to find provider info for |Unknown URI content://)com.google.android.gsf.gservices|FATAL EXCEPTION|crash:' "$D/log"; then exit 1; fi
test -s "$D/data/user_de/0/com.google.android.gsf/databases/gservices.db" || test -s "$D/data/user/0/com.google.android.gsf/databases/gservices.db"
echo 'GSF provider: ok'
