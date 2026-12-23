# Contributing to Slash

## Development Setup

1. Install Rust 1.88 or newer with [rustup](https://rustup.rs/).
2. Clone the repository:
   ```bash
   git clone https://github.com/lance0/slash.git
   cd slash
   ```
3. Install [just](https://just.systems/) and the target used for the no-std check:
   ```bash
   cargo install --locked just
   rustup target add thumbv7em-none-eabi
   ```
4. Run the standard local checks before opening a pull request:
   ```bash
   just check
   ```

`just msrv` runs the tests on the minimum supported Rust version.

### Pre-commit hooks

The hooks run formatting and Clippy on each commit and the tests before each push:

```bash
cargo install --locked prek
just install-hooks
```

## What to build

[SPEC.md](docs/SPEC.md) Part 1 is the contract for v0.1, and Part 2 is a roadmap that
isn't open for work yet. [CRATE_MAP.md](docs/CRATE_MAP.md) splits v0.1 into slices.
Please open an issue before starting anything outside the current slice.

- `slash-hash` has no dependencies, no features and no unsafe code.
- Changing a key's identity, size or hash words means changing the SPEC first.
- Tests decode hash words with their own decoder, written from SPEC section 4.
- Performance and spread claims name the hasher, its version and the target, and
  report losses too.

## Pull Request Process

1. Create a feature branch from `main`.
2. Make one coherent change, with tests.
3. Run `just check`.
4. Add a line under `[Unreleased]` in [CHANGELOG.md](CHANGELOG.md) if users will notice.
5. Title the pull request `type(scope): summary`, such as `feat(key): add prefix keys`.

## Questions?

Open an issue on GitHub: https://github.com/lance0/slash/issues
