#!/bin/bash
# dist-android.sh <image dir> <out.apk>: Android ARM64. Send openjdk-classes-src.tar.gz with the package.
# PROFILE=release: a small program, which takes long to build. KEY=<keystore> signs with that key (password android), otherwise with the one for tests.
set -e
[ "$#" = 2 ] || { echo "usage: $0 <image dir> <out.apk>" >&2; exit 2; }
cd "$(dirname "$0")/.."; . tools/dev/android-env.sh; I=$(realpath "$1"); O=$(realpath -m "$2"); A=aarch64; L=arm64-v8a; P=${PROFILE:-quick}; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
# Private guest build only. Never run the archive's recovery scripts or mix these packages with microG.
if [ -n "${NIKGAPPS_ZIP:-}" ]; then
    [ -z "${MICROG_DIR:-}" ] || { echo 'Choose either NIKGAPPS_ZIP or MICROG_DIR' >&2; exit 2; }
    cp -- "$NIKGAPPS_ZIP" "$T/core.zip"
    (cd "$T" && echo 'a56ad7da66e51a6cd1af0b0fb39a1ac167739161624115276b7f8d00633fd0f8  core.zip' | sha256sum -c -)
fi
bash tools/licences.sh "$I" "$(dirname "$O")"
cargo build --profile $P -p tinydroid --target $A-linux-android --no-default-features
cp -r android $T/app; D=$T/app; mkdir -p $D/lib/$L $D/assets $D/res/drawable; cp apps/home/res/drawable/ic.xml $D/res/drawable/; cp LICENSE NOTICE $D/assets/
$ALAT/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip -o $D/lib/$L/libtinydroid.so target/$A-linux-android/$P/tinydroid
# Optional, unmodified microG release APKs. Never install these on the host Android system.
if [ -n "${MICROG_DIR:-}" ]; then
    (cd "$MICROG_DIR" && sha256sum -c - <<'HASHES'
9538d04e2a9dec0d4bc6bf1fdc6f10fa1d538633b5c2bef828f4225ab3fe2390  com.google.android.gms-252432038.apk
8d4cd000ea32321e6a26f5aa81781d38f9a245420a46061122564b7d284fc82e  com.android.vending-85222538.apk
HASHES
    )
    mkdir "$D/assets/guest"
    cp "$MICROG_DIR"/{com.google.android.gms-252432038,com.android.vending-85222538}.apk "$D/assets/guest/"
fi
SYS=$I WSYS=$T/image bash tools/dev/winimage.sh; N=apex/com.android.i18n/etc/icu
cp target/tinydroid.dex $T/image/system/framework/; cp target/home.apk $T/image/system/app/; cp java/icu/translit66l.dat $T/image/$N/; python3 -B tools/words.py $T/image; python3 tools/arrange.py $T/image
if [ -n "${NIKGAPPS_ZIP:-}" ]; then
    sed -i 's/package="id.tinydroid.host"/package="id.tinydroid.host.nik"/;s/android:label="Tinydroid"/android:label="Tinydroid Nik"/' "$D/AndroidManifest.xml"
    sed -i 's/^package id.tinydroid.host;$/package id.tinydroid.host.nik;/' "$D/src/id/tinydroid/host/Main.java"
    # NikGapps-core-arm64-11-20260204-signed.zip. Keep the Store's four splits beside its base.
    A="$T/image/system/app"
    mkdir "$A/Phonesky"
    for p in GmsCore GoogleServicesFramework GoogleCalendarSyncAdapter GoogleContactsSyncAdapter GooglePlayStore; do
        unzip -p "$T/core.zip" "AppSet/Core/$p.zip" > "$T/part.zip"
        if [ "$p" = GooglePlayStore ]; then
            unzip -jq "$T/part.zip" '*.apk' -d "$A/Phonesky"
            mv "$A/Phonesky/Phonesky.apk" "$A/Phonesky/base.apk"
        else
            unzip -jq "$T/part.zip" '*.apk' -d "$A"
        fi
    done
    for apk in "$A"/{GoogleServicesFramework,PrebuiltGmsCore,GoogleCalendarSyncAdapter,GoogleContactsSyncAdapter}.apk "$A"/Phonesky/{base,split_config.en,split_config.arm64_v8a,split_phonesky_data_loader,split_phonesky_data_loader.config.arm64_v8a}.apk; do
        test -s "$apk" || { echo "Missing guest APK: $apk" >&2; exit 1; }
    done
fi
(cd $T/image && zip -q -9 -r $D/assets/image.zip .)
RELEASE=1 bash tests/apk.sh $D "$O"
