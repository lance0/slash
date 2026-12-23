set shell := ["bash", "-euo", "pipefail", "-c"]

# List the available maintainer commands.
default:
    @just --list

# Run the standard pre-PR checks.
check: fmt-check lint test doc no-std no-deps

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

# Run the tests on the minimum supported Rust version.
msrv:
    cargo +1.88 test --locked --workspace

# Fuzz one target for a minute: `just fuzz identity` or `just fuzz map 600`.
# The library has no unsafe code, so the address sanitizer would only slow it down.
fuzz target seconds="60":
    cd crates/slash-hash && cargo +nightly fuzz run --sanitizer none {{target}} -- -max_total_time={{seconds}}

# Install the configured pre-commit and pre-push hooks.
install-hooks:
    prek install
