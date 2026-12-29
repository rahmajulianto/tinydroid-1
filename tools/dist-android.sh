#!/bin/bash
# dist-android.sh <image dir> <out.apk>: Android ARM64. Send openjdk-classes-src.tar.gz with the package.
# PROFILE=release: a small program, which takes long to build. KEY=<keystore> signs with that key (password android), otherwise with the one for tests.
set -e
[ "$#" = 2 ] || { echo "usage: $0 <image dir> <out.apk>" >&2; exit 2; }
cd "$(dirname "$0")/.."; . tools/dev/android-env.sh; I=$(realpath "$1"); O=$(realpath -m "$2"); A=aarch64; L=arm64-v8a; P=${PROFILE:-quick}; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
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
(cd $T/image && zip -q -9 -r $D/assets/image.zip .)
RELEASE=1 bash tests/apk.sh $D "$O"
