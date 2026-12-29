#!/bin/bash
# signing-history.sh <directory of unpacked Nik Core APKs>
set -eu
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
B=${ALAT:-$HOME/tinydroid-alat}/android-15
cp "$1"/{PrebuiltGmsCore,Phonesky}.apk "$T/"
verify() { java -cp "$B/lib/apksigner.jar" tools/SigningHistory.java "$@"; }
verify "$T"/*.apk
test ! -e "$T/Phonesky.apk.lineage"
python3 - "$T/PrebuiltGmsCore.apk.lineage" <<'PY'
import base64, hashlib, struct, sys
with open(sys.argv[1], 'rb') as f:
    assert struct.unpack('>I', f.read(4))[0] == 2
    for digest in ['f0fd6c5b410f25cb25c3b53346c8972fae30f8ee7411df910480ad6b2d60db83',
                   '7ce83c1b71f3d572fed04c8d40c5cb10ff75e6d87d9df6fbd53f0468c2905053']:
        flags, size = struct.unpack('>IH', f.read(6))
        assert flags == 23 and hashlib.sha256(base64.b64decode(f.read(size))).hexdigest() == digest
    assert not f.read()
PY
printf 'bad' | dd of="$T/Phonesky.apk" bs=1 seek=64 conv=notrunc status=none
if verify "$T/Phonesky.apk" 2>/dev/null; then echo 'Modified APK accepted' >&2; exit 1; fi
