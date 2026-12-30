#!/bin/sh
# Checks the repository.
#   sh scripts/check.sh            everything
#   sh scripts/check.sh --lint     everything but the tests
#   sh scripts/check.sh <part>…    some of it, as the CI does on several machines at once. The parts are
#       source lint lint-ios lint-android lint-linux docs test test-bundled
set -eu
cd "$(dirname "$0")/.."

# The build script of SQLite compiles C, for which each platform needs a compiler. Nothing is linked, so the one for Android
# does for Linux too.
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
compilers="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin 2>/dev/null | sort -V | tail -n 1)"
export CC_aarch64_linux_android="$compilers/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$compilers/llvm-ar"
if [ "$(uname)" != Linux ]; then
    export CC_x86_64_unknown_linux_gnu="$compilers/x86_64-linux-android30-clang"
    export CFLAGS_x86_64_unknown_linux_gnu="--target=x86_64-linux-android30"
    export AR_x86_64_unknown_linux_gnu="$compilers/llvm-ar"
fi

lint_for() {
    if ! rustup target list --installed | grep -q "^$1$"; then
        echo "skipped: rustup target add $1"
    elif [ "$1" != aarch64-apple-ios-sim ] && [ "$(uname)" != Linux ] && [ -z "$compilers" ]; then
        echo "skipped: there is no Android NDK in $sdk"
    else
        cargo clippy --workspace --all-targets --target "$1" -- -D warnings
    fi
}

run_part() {
    echo "== $1"
    case "$1" in
        source)
            cargo fmt --all --check
            python3 -B scripts/check_source.py
            python3 -B scripts/check_docs.py
            python3 -B -m unittest discover --start-directory scripts --pattern '*_test.py' --quiet
            ;;
        lint) cargo clippy --workspace --all-targets -- -D warnings ;;
        lint-ios) lint_for aarch64-apple-ios-sim ;;
        lint-android) lint_for aarch64-linux-android ;;
        lint-linux) lint_for x86_64-unknown-linux-gnu ;;
        docs) RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps ;;
        test) cargo test --workspace --no-fail-fast ;;
        test-bundled) cargo test --no-fail-fast --package aratu-db-engine --package aratu-db --features aratu-db/bundled ;;
        *)
            echo "there is no part $1" >&2
            exit 2
            ;;
    esac
}

lints="source lint lint-ios lint-android lint-linux docs"
case "${1:-}" in
    '') set -- $lints test test-bundled ;;
    --lint) set -- $lints ;;
esac
for part in "$@"; do
    run_part "$part"
done
