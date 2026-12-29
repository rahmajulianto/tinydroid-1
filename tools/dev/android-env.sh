# source me: cargo for Android, with the NDK in $ALAT/ndk
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
[ ! -d "$ALAT/cargo" ] || export RUSTUP_HOME=$ALAT/rustup CARGO_HOME=$ALAT/cargo PATH=$ALAT/cargo/bin:$PATH
B=$ALAT/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
export CC_aarch64_linux_android=$B/aarch64-linux-android29-clang AR_aarch64_linux_android=$B/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
