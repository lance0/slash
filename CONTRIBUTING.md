# Contributing to slash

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

`just msrv` runs the tests on the minimum supported Rust version. `just lab` measures how keys
spread and how many bytes tables take. To time lookups, run `just speed-build` and then
`just speed RESULTS CORE FILE...` on a quiet Linux machine. The
[design](docs/design.md#6-memory-and-speed-tests) has the rules.

These need extra tools, and only matter if you change a key or its hash words:

| Command | What it does | Needs |
|---|---|---|
| `just kani` | Proves the Rust code for every input | [Kani](https://model-checking.github.io/kani/install-guide.html) 0.68.0 |
| `just check-keys` | Checks the Lean proofs and replays their cases | [elan](https://github.com/leanprover/elan) |
| `just fuzz identity` | Fuzzes one target for a minute | [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) and nightly Rust |

### Pre-commit hooks

The hooks run formatting and Clippy on each commit and the tests before each push:

```bash
cargo install --locked prek
just install-hooks
```

## What to build

v0.1 is released. Fixes and documentation are welcome. Please open an issue first for a new
key, or for anything from the [roadmap](ROADMAP.md).

The [contract](docs/contract.md) defines v0.1, and the [crate map](docs/crate-map.md) shows
where the code lives.

- `slash-hash` has no dependencies, no features and no unsafe code.
- Changing a key's identity, size or hash words means changing the contract first.
- Tests decode hash words with their own decoder, written from contract section 4.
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
