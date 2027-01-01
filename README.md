# slash

<p align="center">
  <img src="https://raw.githubusercontent.com/lance0/slash/main/assets/slash-banner.png" alt="slash: hashing for network keys. A pixel-art hedgehog in a top hat plays guitar." width="600">
</p>

Checked, canonical IPv6 and IPv4 keys for Rust hash maps. They work in any map with any
hasher.

[![crates.io](https://img.shields.io/crates/v/slash-hash)](https://crates.io/crates/slash-hash)
[![docs.rs](https://img.shields.io/docsrs/slash-hash)](https://docs.rs/slash-hash)
[![CI](https://github.com/lance0/slash/actions/workflows/ci.yml/badge.svg)](https://github.com/lance0/slash/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/lance0/slash/blob/main/LICENSE-MIT)
[![Sponsor](https://img.shields.io/badge/Sponsor-lance0-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/lance0)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-tip-ff5e5b?logo=ko-fi)](https://ko-fi.com/lance0)

```rust
use slash_hash::V6Prefix;
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Count requests per IPv6 customer network. Host bits are cleared for you.
    let mut hits: HashMap<V6Prefix, u32> = HashMap::new();
    for client in ["2001:db8::1", "2001:db8::2"] {
        *hits.entry(V6Prefix::new(client.parse()?, 64)?).or_default() += 1;
    }
    assert_eq!(hits[&V6Prefix::new("2001:db8::".parse()?, 64)?], 2);
    Ok(())
}
```

**Status:** v0.1 is the first release. The API and hash words may change before 1.0.

## Why use it

- **Hard to get wrong.** `192.0.2.1/24` and `192.0.2.0/24` build the same key, and a bad
  prefix length is an error.
- **Small path keys.** A prefix plus its BGP Add-Path ID has no padding: 9 bytes for IPv4 and
  21 for IPv6.
- **Defined hash input.** What each key feeds a hasher is documented and tested.
- **Plain Rust.** Ordinary `Hash` and `Eq`, `no_std`, no dependencies, no unsafe code.

slash doesn't parse networks or do subnet math. Use
[`ipnet`](https://crates.io/crates/ipnet) or [`cidr`](https://crates.io/crates/cidr) for
that, and slash to look networks up. The
[comparison](https://github.com/lance0/slash/blob/main/docs/comparison.md) says when to use
which.

## Install

```sh
cargo add slash-hash
```

Requires Rust 1.88 or newer. Raising that is a minor release, noted in the changelog.

## Which key

| You look up | One family | Both families in one table |
|---|---|---|
| Addresses | `V6Addr`, `V4Addr` | `Addr` |
| Networks | `V6Prefix`, `V4Prefix` | `Prefix` |
| Routes with a path ID | `V6Path`, `V4Path` | `Path` |

## Fast hashers and security

The keys also work with a faster hasher such as Fx, from
[`rustc-hash`](https://crates.io/crates/rustc-hash):

```rust
use rustc_hash::FxHashMap;
use slash_hash::{V4Path, V4Prefix};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Two routes to one network, told apart by path ID.
    let network = V4Prefix::new("192.0.2.0".parse()?, 24)?;
    let mut next_hops: FxHashMap<V4Path, &str> = FxHashMap::default();
    next_hops.insert(V4Path::new(network, 1), "198.51.100.1");
    next_hops.insert(V4Path::new(network, 2), "198.51.100.2");
    assert_eq!(next_hops[&V4Path::new(network, 2)], "198.51.100.2");
    Ok(())
}
```

**Fx has no seed, so colliding keys are easy to construct.** If someone you don't trust can
choose the keys, use a randomly seeded hasher built for that, such as the standard library's
default. slash provides no additional collision-resistance guarantee; security depends on
the chosen hasher and workload. See
[contract section 6](https://github.com/lance0/slash/blob/main/docs/contract.md#6-security)
and the [security policy](https://github.com/lance0/slash/blob/main/SECURITY.md).

## Memory

Key sizes, and the bytes a `hashbrown` set of them takes on x86-64:

| Set | `ipnet` key | slash key | `ipnet` set | slash set |
|---|---|---|---|---|
| 1M IPv4 prefixes | 5 bytes | 5 bytes | 12.0 MiB | 12.0 MiB |
| 200k IPv6 prefixes | 17 bytes | 17 bytes | 4.5 MiB | 4.5 MiB |
| 1M IPv4 paths | 12 bytes | **9 bytes** | 26.0 MiB | **20.0 MiB** |
| 200k IPv6 paths | 24 bytes | **21 bytes** | 6.3 MiB | **5.5 MiB** |
| 1M IPv4 prefixes, either-family type | 18 bytes | 18 bytes | 38.0 MiB | 38.0 MiB |
| 1M IPv4 paths, either-family type | 24 bytes | **22 bytes** | 50.0 MiB | **46.0 MiB** |

- **Bare prefixes are the same size as `ipnet`'s.** Only path keys are smaller. An `ipnet`
  path here is a network next to a `u32`.
- **Splitting a table by family saves far more memory than any key type.** 1M IPv4 prefixes
  take 12.0 MiB with their own type and 38.0 MiB with one that can also hold IPv6.

## Speed

Speed isn't the reason to pick slash. It is slower than `ipnet` in most tables here and
faster in a few.

| Lookups | Hasher | slash next to `ipnet` |
|---|---|---|
| Public IPv4 and IPv6 tables, hits and misses | Fx | from 9% faster to 12% slower |
| 200,000 scattered IPv6 networks, hits | Fx | 12 to 15% slower |
| The same in a std `HashMap`, hits | Fx | 20 to 21% slower |
| 1M scattered IPv4 networks, hits | Fx | within 2% |
| Scattered IPv4 and IPv6 networks, misses | Fx | 5 to 13% slower |
| Tables of 4,096 keys, hits and misses | Fx | up to 23% slower |
| 1M IPv4 and IPv6 paths in one table, hits | Fx | 2 to 6% slower than `(IpNet, u32)` |
| 60,000 consecutive IPv6 `/64`s, hits | Fx | about 64 times faster |
| IPv4 or IPv6 networks, hits | std | within about 4% |
| 1M IPv4 and IPv6 paths in one table, hits | std | 1.6 to 1.8 times faster than `(IpNet, u32)` |

- **Scattered** networks are at random places, with lengths like a real table's.
- **Consecutive `/64`s** are so far apart because `ipnet` keys cluster there under Fx.
  `ipnet` with foldhash doesn't cluster, so switching hashers also fixes it.
- **Paths with the std hasher** gain most in a table of both families. In a rough separate
  check, a table of one family gained only 3 to 15%. A faster hasher speeds up both crates
  and removes the difference.

Measured on x86-64 (Zen 4) with `rustc-hash` 2.1.4, in `hashbrown` tables unless the row says
otherwise. The
[design](https://github.com/lance0/slash/blob/main/docs/design.md#result-for-v01) has the
rules and the full report. Lookups on aarch64 have only been timed synthetically in a Linux
VM, not under the full protocol on physical hardware, and
[two key patterns](https://github.com/lance0/slash/blob/main/docs/design.md#known-weak-patterns)
spread worse there in simulation.

## Documentation

| Page | What it covers |
|---|---|
| [Comparison](https://github.com/lance0/slash/blob/main/docs/comparison.md) | slash next to `ipnet` and `cidr`, and when to use each |
| [Contract](https://github.com/lance0/slash/blob/main/docs/contract.md) | Keys, API and hash words for v0.1 |
| [Design](https://github.com/lance0/slash/blob/main/docs/design.md) | Reasons, tests and measurement rules |
| [Crate map](https://github.com/lance0/slash/blob/main/docs/crate-map.md) | Layout and build order |
| [Roadmap](https://github.com/lance0/slash/blob/main/ROADMAP.md) | Proposed releases after v0.1 |
| [Contributing](https://github.com/lance0/slash/blob/main/CONTRIBUTING.md) | Setup, checks and pull requests |
| [Changelog](https://github.com/lance0/slash/blob/main/CHANGELOG.md) | Release history |

## License

Licensed under either of
[Apache License, Version 2.0](https://github.com/lance0/slash/blob/main/LICENSE-APACHE) or
[MIT license](https://github.com/lance0/slash/blob/main/LICENSE-MIT) at your option.
