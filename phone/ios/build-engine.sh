#!/bin/sh
# Builds the Rust engine for what Xcode is building, and puts it where the app links it from.
set -e
export PATH="$HOME/.cargo/bin:$PATH"
case "$PLATFORM_NAME" in
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  *) target=aarch64-apple-ios ;;
esac
if [ "$CONFIGURATION" = Release ]; then flags=--release; kind=release; else flags=; kind=debug; fi
root="$SRCROOT/../.."
# Xcode's own compiler settings would reach the build scripts, which run on the Mac.
unset SDKROOT IPHONEOS_DEPLOYMENT_TARGET
env -u LIBRARY_PATH IPHONEOS_DEPLOYMENT_TARGET=18.0 cargo build --locked --manifest-path "$root/Cargo.toml" -p wisp-phone --target $target $flags
mkdir -p "$SRCROOT/build/engine/$PLATFORM_NAME"
cp -c "$root/target/$target/$kind/libwisp_phone.a" "$SRCROOT/build/engine/$PLATFORM_NAME/"
# Old copies of the engine go, or they pile up (Xcode may not find node: then the next build does it).
if command -v node >/dev/null; then node "$root/scripts/rust.mjs" tidy || true; fi
