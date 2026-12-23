# slash crate map

- **Status:** v0.1, the first release, was built this way
- **Contract:** [contract.md](contract.md)
- **Reasons and tests:** [design.md](design.md)

This page shows where the code lives and the order it was built in. The slices in section 3 built v0.1 and nothing else, and all of them are done. Section 4 maps the later releases.

## 1. Layout

```text
slash/
├── Cargo.toml                 workspace, resolver 3
├── Cargo.lock                 committed
├── README.md                  also the crates.io page
├── CONTRIBUTING.md  CHANGELOG.md  ROADMAP.md  SECURITY.md
├── LICENSE-MIT  LICENSE-APACHE
├── justfile                   local checks
├── .github/workflows/         ci, fuzz and proofs
├── assets/                    README banner and mascot
├── docs/
│   ├── README.md              index
│   ├── results/               the speed report behind G4
│   └── contract.md  design.md  crate-map.md  comparison.md  releasing.md
├── formal/keys/               Lean model, proofs and case writer
└── crates/
    ├── slash-hash/            the only published crate
    │   ├── Cargo.toml
    │   ├── src/
    │   │   ├── lib.rs         no_std, exports
    │   │   ├── error.rs       PrefixError
    │   │   ├── encode.rs      tags, first word, IPv6 write
    │   │   └── key.rs         key types, layout, Hash, Display, assertions
    │   ├── fuzz/              its own workspace: `identity` and `map` targets
    │   └── tests/
    │       ├── encoding.rs    vectors, round trip, enums
    │       ├── keys.rs        construction and errors
    │       ├── maps.rs        model test, all-collide hasher, hostile set
    │       ├── model.rs       replay of the Lean cases
    │       └── proofs.rs      Kani proofs
    └── slash-lab/             slice 3, publish = false
        ├── Cargo.toml
        ├── speed.sh           builds and runs the speed test
        └── src/
            ├── main.rs        `spread`, `memory`, `speed`, `report`
            ├── baseline.rs    tuple, ipnet, layout control
            ├── routes.rs      seeded synthetic routes, public table reader
            ├── spread.rs      table simulator, limits, hostile sets
            ├── speed.rs       arms, cells, rounds
            └── report.rs      noise bar and verdicts for three builds
```

`slash-hash` never depends on the lab or on rustbgpd. Create a file in the slice that needs it, and not before.

### Size to expect

These are estimates. The library figures come from a throwaway sketch of this API, which took about 320 formatted lines with thin docs.

| File | Lines with docs |
|---|---|
| `lib.rs` | 40 |
| `error.rs` | 30 |
| `encode.rs` | 60 |
| `key.rs` | 370 |
| **Library** | **about 500** |
| `tests/` | 400 |
| `slash-lab/` | 700 |

If the v0.1 library passes 800 lines, something from the roadmap has crept in.

## 2. Manifests

- Edition 2024. MIT OR Apache-2.0. Minimum Rust 1.88, checked in CI with a real 1.88 build.
- `slash-hash`: no dependencies and no features. `rustc-hash` is a dev-dependency.
- `slash-lab`: `rustc-hash`, `ipnet` and `hashbrown`, the last two with default features off.
- Pin `rustc-hash` to one exact version in both, such as `=2.1.4`. The spread results belong to that version.
- Lints: `unsafe_code = "forbid"`, `missing_docs = "warn"`. The counting allocator in the lab needs `unsafe`, so the lab sets `unsafe_code = "deny"` and allows it in that one module.
- `Ipv4Addr::from_octets` is newer than 1.88. Use `from_bits(u32::from_be_bytes(..))`, which is also `const`.

## 3. Slices for v0.1

One slice, one pull request. Stop at each "done when".

### Slice 1: prefixes, start to finish

Build the workspace, CI, `V6Prefix`, `V4Prefix`, `PrefixError` and `encode.rs`. No enums, addresses or paths yet.

1. Create the workspace and `slash-hash` with the manifests above.
2. Write `encode.rs`: tags 3 and 4, `head(tag, payload)`, and one writer for IPv6.
3. Write the two prefix types, both `#[repr(C)]`: `new`, `strict`, `addr`, `prefix_len`, `Display`, `Debug`, `Hash`.
4. Add compile-time size and alignment assertions.
5. Write `encoding.rs` and `keys.rs` for these two types.
6. Add CI: format, clippy with warnings denied, tests, docs, the minimum Rust version, aarch64, and one target with no std.

**Done when**

- [x] `size_of::<V6Prefix>() == 17` and `size_of::<V4Prefix>() == 5`, both with alignment 1, checked at compile time.
- [x] The four prefix rows of the contract's vector table pass.
- [x] Every length from 0 to 128 and 0 to 32 round-trips through the separate decoder.
- [x] Lengths 129 and 33 return `LengthOutOfRange`. `strict` returns `HostBitsSet` for `2001:db8::1/64` and `192.0.2.1/24`.
- [x] Dropping the tag, the length or half the address each fails a test. Say which test in the pull request, then undo the change.
- [x] CI is green, `cargo tree -p slash-hash -e normal` shows one package, and there is no unsafe code.

### Slice 2: the rest of the keys

Add `V6Addr`, `V4Addr`, `V6Path`, `V4Path`, the three `#[repr(u8)]` enums, the `From` impls and `maps.rs`.

**Done when**

- [x] Every contract vector and size passes.
- [x] Each enum writes the same words as the key inside it.
- [x] The map model test passes with the std hasher, with Fx, and with every digest equal.
- [x] The built-to-collide set in design section 4 shares one digest under Fx, and a map of it still answers every lookup.
- [x] Every mutant in design section 3 fails a test. **This closes G0 and G1.**

### Slice 3: spread and memory

Create `slash-lab` with `baseline.rs`, `routes.rs`, `spread.rs` and the `spread` and `memory` commands.

**Done when**

- [x] Every structured set in design section 4 is within its limits with control groups of 16 (x86-64) and 8 (aarch64), except the known patterns listed there. The public table can wait for slice 4.
- [x] Writing the IPv6 address as two plain `u64` words makes the `/20` set fail. This proves that the test can fail.
- [x] `spread` also prints the tuple, `ipnet` and the hostile set, and names the pinned Fx version.
- [x] `memory` matches the table in design section 6 to the byte count it is built from. **This closes G3.**

### Slice 4: speed

Add `speed.rs` and run design section 6 on the quiet machine.

**Done when**

- [x] Every arm runs every cell it applies to, and the layout control's shift is in the report.
- [x] The slash and headroom arms walk the same query array, and the report calls the result an estimate.
- [x] The deciding hit cells are also run with the std hasher.
- [x] The public routing table passes the spread limits. **This closes G2.**
- [x] The report says pass, fail, inconclusive or invalid for G4, with every cell. **This closes G4.**

### Slice 5: publish

Finish the README and the changelog. Publishing itself waits for the owner's go.

**Done when**

- [x] The README has an IPv6 example with the std hasher first, then an Fx example next to contract section 6.
- [x] It says plainly that bare prefixes are the same size as `ipnet`'s.
- [x] `cargo publish --dry-run` passes, and the package name is checked again. **This closes G5.**

## 4. After v0.1

The [roadmap](../ROADMAP.md) has the scope, the identity rules and the start condition of each release. This table only says where the code would go. Line counts are rough guesses.

| Release | New files | Library lines |
|---|---|---|
| v0.2 Everyday | `scoped.rs`, `parse.rs`, `order.rs`, `convert.rs` behind features, a parsing fuzz target | 400 |
| v0.3 VPN | `vpn.rs` | 250 |
| v0.4 Flows | `flow.rs` | 350 |
| v0.5 Ethernet and EVPN | `ether.rs`, `evpn.rs` | 500 |
| v0.6 Bytes | `bytes.rs`, an optional `zerocopy` feature, a C header, an eBPF example | 300 |
| v1.0 Stable | none | 0 |
| Mixer track | its own crate | 150 |

Before starting any of them:

1. Its start condition in the roadmap is true. Write down who asked for it.
2. Its identity rules move from the roadmap into the contract, with every "to decide" settled.
3. Its draft words pass G1 and G2, and its test vectors are in contract section 4.
4. It gets its own slices here, written like the ones above.

## 5. Review checklist

For every change to the library or its claims:

- No lossy cast, and no field missing from `Eq` or from the words.
- Every first word carries a tag, and no tag has two word counts.
- Structs are `repr(C)`, mixed enums are `repr(u8)`, and enum `Hash` impls are written by hand.
- Every claim against `ipnet` or `cidr` is made against that crate and not only against a mixed enum.
- Spread claims name the hasher, its version and 64-bit targets.
- README claims match a result in the lab, losses included.
- Nothing says fastest, secure or production-ready.
