set shell := ["bash", "-euo", "pipefail", "-c"]

# List the available maintainer commands.
default:
    @just --list

# Run the standard pre-PR checks.
check: fmt-check lint test doc no-std no-deps package

# Format the workspace.
fmt:
    cargo fmt --all

# Check formatting without changing files.
fmt-check:
    cargo fmt --all -- --check

# Lint with warnings denied.
lint:
    cargo clippy --locked --workspace --all-targets -- -D warnings

# Run the tests, doc examples included.
test:
    cargo test --locked --workspace

# Build documentation with warnings denied.
doc:
    cargo doc --locked --workspace --no-deps

# Build the library for a target with no std.
no-std:
    cargo build --locked -p slash-hash --target thumbv7em-none-eabi

# Check that the library has no dependencies.
no-deps:
    test "$(cargo tree --locked -p slash-hash -e normal --prefix none | wc -l)" -eq 1

# Check that the published package builds on its own.
package:
    cargo package --locked --allow-dirty -p slash-hash

# Run the tests as if on a big-endian machine. The hash words must not change.
big-endian:
    cargo +nightly miri test --locked -p slash-hash --test encoding --test keys --target s390x-unknown-linux-gnu

# Count the bytes that tables take, check how keys spread, and check that the speed test runs.
# Give files of public routes, one prefix per line, to check those too.
lab *files:
    cargo run --release --locked -p slash-lab -- memory
    cargo run --release --locked -p slash-lab -- spread {{files}}
    cargo run --release --locked -p slash-lab -- speed --smoke {{files}} >/dev/null

# Build the speed test three times, each with another function alignment.
speed-build:
    crates/slash-lab/speed.sh build target/speed

# Measure those builds on one core of a quiet machine, and judge them. Compiles nothing.
speed results core *files:
    crates/slash-lab/speed.sh run target/speed {{results}} {{core}} {{files}}

# Run the tests on the minimum supported Rust version.
msrv:
    cargo +1.88 test --locked --workspace

# Fuzz one target for a minute: `just fuzz identity` or `just fuzz map 600`.
# The library has no unsafe code, so the address sanitizer would only slow it down.
fuzz target seconds="60":
    cd crates/slash-hash && cargo +nightly fuzz run --sanitizer none {{target}} -- -max_total_time={{seconds}}

# Check the key proofs in Lean and replay the spec's cases through the library.
check-keys:
    bash formal/keys/check.sh

# Prove the Rust constructors, equality and hashing with Kani.
kani:
    cargo kani -p slash-hash --tests

# Install the configured pre-commit and pre-push hooks.
install-hooks:
    prek install
