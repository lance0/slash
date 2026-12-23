# slash

<p align="center">
  <img src="assets/slash-banner.png" alt="slash: hashing for network keys. A pixel-art hedgehog in a top hat plays guitar." width="600">
</p>

Hashing for network keys: checked IPv6 and IPv4 address, prefix and route keys
for Rust maps. They work in any map with any hasher.

[![CI](https://github.com/lance0/slash/actions/workflows/ci.yml/badge.svg)](https://github.com/lance0/slash/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE-MIT)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-tip-ff5e5b?logo=ko-fi)](https://ko-fi.com/lance0)

**Status:** early development toward v0.1. Nothing is published yet, and the API
and hash words may change before 1.0.

## What it is for

- **One network, one key.** `192.0.2.1/24` and `192.0.2.0/24` build the same key,
  and a bad prefix length is an error.
- **Defined hash words.** The words each key feeds a hasher are specified and tested.
- **Plain Rust.** Ordinary `Hash` and `Eq`, `no_std`, no dependencies, no unsafe code.

Bare prefixes are the same size as those in [`ipnet`](https://crates.io/crates/ipnet)
and [`cidr`](https://crates.io/crates/cidr). Use those crates to work with networks,
and slash to look them up.

## Documentation

| File | What it covers |
|---|---|
| [Comparison](docs/comparison.md) | slash next to `ipnet` and `cidr`, and when to use each |
| [Contract](docs/contract.md) | Keys, API and hash words for v0.1 |
| [Design](docs/design.md) | Reasons, tests and measurement rules |
| [Crate map](docs/crate-map.md) | Layout and build order |
| [Roadmap](ROADMAP.md) | Proposed releases after v0.1 |
| [Contributing](CONTRIBUTING.md) | Setup, checks and pull requests |
| [Changelog](CHANGELOG.md) | Release history |

## Security

slash provides no additional collision-resistance guarantee; security depends on
the chosen hasher and workload. If someone you don't trust can choose the keys, use
a randomly seeded hasher built for that, such as the standard library's default.
See [contract section 6](docs/contract.md#6-security) and the [security policy](SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
