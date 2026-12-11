#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
installed=$(rustup target list --installed)
if [[ $(uname -s) == Darwin && "$installed" == *aarch64-apple-ios-sim* ]]; then
    IPHONEOS_DEPLOYMENT_TARGET=15.0 cargo clippy --locked -p bruhs-mobile -p bruhs-device -p bruhs-mobile-client --target aarch64-apple-ios-sim -- -D warnings
else
    echo 'Skipping iOS target check (requires macOS and the aarch64-apple-ios-sim target).'
fi
if [[ "$installed" == *aarch64-linux-android* ]]; then
    # ring compiles native objects even for cargo check.
    if [[ -z "${CC_aarch64_linux_android:-}" ]]; then
        sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-"$HOME/Library/Android/sdk"}}
        ndk=${ANDROID_NDK_HOME:-"$sdk/ndk"}
        compiler=$(find "$ndk" -name aarch64-linux-android24-clang 2>/dev/null | sort | tail -1) || true
        if [[ -n "$compiler" ]]; then
            export CC_aarch64_linux_android="$compiler"
            export AR_aarch64_linux_android="$(dirname "$compiler")/llvm-ar"
        fi
    fi
    cargo check --locked -p bruhs-mobile-client -p bruhs-device --target aarch64-linux-android
else
    echo 'Skipping Android target check (aarch64-linux-android is not installed).'
fi
