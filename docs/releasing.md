# Releasing slash

Only `slash-hash` is published. Steps marked **owner** need the owner's go and their
crates.io or GitHub account. The commands use 0.1.0 as the example version.

## 1. Check

1. Every v0.1 gate in [contract section 5](contract.md#5-gates) is closed, and CI is green
   on `main`.
2. Run the local checks:
   ```bash
   just check
   just msrv
   just lab
   ```
   If a key, its hash words or the pinned `rustc-hash` changed since the last release, also
   repeat the speed run in [design section 6](design.md#6-memory-and-speed-tests), and update
   the README's speed table from its report.
3. If a key or its hash words changed since the last release, also run `just big-endian`,
   `just kani`, `just check-keys` and `just fuzz identity`.
4. **First release only:** check that the name is still free. This should find nothing:
   ```bash
   cargo info slash-hash --registry crates-io
   ```
5. **Later releases:** check that the version number fits the API changes. This compares
   with the latest version on crates.io, so it can't run before the first release:
   ```bash
   cargo install --locked cargo-semver-checks
   cargo semver-checks -p slash-hash
   ```
   It doesn't see hash words. A change to them needs its own line in the changelog.

## 2. Prepare the release pull request

1. Set `version` under `[workspace.package]` in `Cargo.toml`. For the first release it is
   already 0.1.0. After a change, run `cargo check --workspace`, and `cargo check` in
   `crates/slash-hash/fuzz`, to update both lock files.
2. In `CHANGELOG.md`, rename `[Unreleased]` to `[0.1.0] - YYYY-MM-DD` and add an empty
   `[Unreleased]` above it.
3. **First release only:**
   - Update the status lines in `README.md`, `ROADMAP.md`, `docs/comparison.md`,
     `docs/contract.md`, `docs/design.md` and `docs/crate-map.md`.
   - Add the crates.io and docs.rs badges to `README.md`. They work once the crate is up.
4. Run `just check` again. **Owner:** merge.

The README on crates.io is the copy inside the package, and it can't change until the next
version. Its links must be full URLs, because crates.io resolves relative ones from
`crates/slash-hash/`.

## 3. Publish

Work from a clean checkout of the merged commit on `main`.

1. Try it without uploading:
   ```bash
   cargo publish --dry-run --locked -p slash-hash
   ```
2. **Owner:** publish. A version can be yanked, but its number can't be used again.
   ```bash
   cargo publish --locked -p slash-hash
   ```
3. **Owner:** tag the same commit and push the tag:
   ```bash
   git tag -a v0.1.0 -m "slash-hash 0.1.0"
   git push origin v0.1.0
   ```
4. **Owner:** create the GitHub release. Copy that version's changelog section into
   `../NOTES.md` first, outside the repository:
   ```bash
   gh release create v0.1.0 --verify-tag --title "slash-hash 0.1.0" --notes-file ../NOTES.md
   ```

## 4. Afterwards

1. Check the [crates.io page](https://crates.io/crates/slash-hash) and its links, the
   [docs.rs build](https://docs.rs/slash-hash) and the badges.
2. In a new project, run `cargo add slash-hash` and build the first README example.
3. **Owner, once:** set up
   [trusted publishing](https://crates.io/docs/trusted-publishing), so later versions need no
   stored token. The first version has to be published by hand. After that, add the
   repository and workflow name in the crate's settings, and add a release workflow with
   `id-token: write` that uses `rust-lang/crates-io-auth-action`. That workflow then does the
   publish step.
