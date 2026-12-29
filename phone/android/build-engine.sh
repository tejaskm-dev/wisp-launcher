#!/usr/bin/env bash
# Builds Wisp's engine for the kinds of phone in $1 (arm64-v8a, armeabi-v7a, x86_64; space between),
# into build/engine/<kind>/libwisp_phone.so. Gradle runs it before every build.
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
OUT=$PWD/build/engine
NDK=${ANDROID_NDK_HOME:-$(ls -d "${ANDROID_HOME:-$HOME/Library/Android/sdk}"/ndk/* | sort -V | tail -1)}
BIN=$(ls -d "$NDK"/toolchains/llvm/prebuilt/*/bin | head -1)
cd ../..
# playit's agent is for testers' apps only, as on computers, until playit agrees in writing.
PLAYIT=$([ "$WISP_TESTER" != 1 ] || echo "--features playit")
# The builder's own folder names stay out of the app.
export RUSTFLAGS="--remap-path-prefix=$PWD=wisp --remap-path-prefix=$HOME=home"
MAP="-ffile-prefix-map=$PWD=wisp -ffile-prefix-map=$HOME=home"
for KIND in ${1:-arm64-v8a}; do
  case $KIND in
    arm64-v8a) T=aarch64-linux-android; C=$T;;
    armeabi-v7a) T=armv7-linux-androideabi; C=armv7a-linux-androideabi;;
    x86_64) T=x86_64-linux-android; C=$T;;
  esac
  V=${T//-/_}
  export "CC_$V=$BIN/${C}26-clang" "CXX_$V=$BIN/${C}26-clang++" "AR_$V=$BIN/llvm-ar" "CFLAGS_$V=$MAP" "CXXFLAGS_$V=$MAP" CARGO_TARGET_$(tr a-z A-Z <<< "$V")_LINKER=$BIN/${C}26-clang
  # 16 KB pages: newer phones need it.
  cargo rustc --locked -p wisp-phone --lib --release $PLAYIT --crate-type cdylib --target $T -- -C link-arg=-Wl,-z,max-page-size=16384 -C strip=symbols
  mkdir -p $OUT/$KIND && cp target/$T/release/libwisp_phone.so $OUT/$KIND/
  # What starts Java for servers on the phone. It's a program, but Android only keeps files named
  # like libraries where it may be run from. Java itself is only made for this kind of phone.
  if [ $KIND = arm64-v8a ]; then
    "$BIN/${C}26-clang" -O2 -Wall -Werror -fPIE -pie -Wl,-z,max-page-size=16384 -s -o $OUT/$KIND/libwispjava.so phone/android/starter/java.c -ldl
  fi
done
# Old copies of the engine go, or they pile up.
if command -v node >/dev/null; then node scripts/rust.mjs tidy || true; fi
