# slash

<p align="center">
  <img src="assets/slash-banner.png" alt="slash: hashing for network keys. A pixel-art hedgehog in a top hat plays guitar." width="600">
</p>

Checked, canonical IPv6 and IPv4 keys for Rust hash maps. They work in any map with any
hasher.

[![CI](https://github.com/lance0/slash/actions/workflows/ci.yml/badge.svg)](https://github.com/lance0/slash/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE-MIT)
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

**Status:** early development toward v0.1. Nothing is published yet, and the API and hash
words may change before 1.0.

## Why use it

- **One network, one key.** `192.0.2.1/24` and `192.0.2.0/24` build the same key, and a
  bad prefix length is an error.
- **Defined hash words.** What each key feeds a hasher is documented and tested.
- **Plain Rust.** Ordinary `Hash` and `Eq`, `no_std`, no dependencies, no unsafe code.

slash doesn't parse networks or do subnet math. Use
[`ipnet`](https://crates.io/crates/ipnet) or [`cidr`](https://crates.io/crates/cidr) for
that, and slash to look networks up. The [comparison](docs/comparison.md) says when to use
which.

Requires Rust 1.88 or newer. Raising that is a minor release, noted in the changelog.

## Documentation

| Page | What it covers |
|---|---|
| [Comparison](docs/comparison.md) | slash next to `ipnet` and `cidr`, and when to use each |
| [Contract](docs/contract.md) | Keys, API and hash words for v0.1 |
| [Design](docs/design.md) | Reasons, tests and measurement rules |
| [Crate map](docs/crate-map.md) | Layout and build order |
| [Roadmap](ROADMAP.md) | Proposed releases after v0.1 |
| [Contributing](CONTRIBUTING.md) | Setup, checks and pull requests |
| [Changelog](CHANGELOG.md) | Release history |

## Security

slash provides no additional collision-resistance guarantee; security depends on the
chosen hasher and workload. If someone you don't trust can choose the keys, use a
randomly seeded hasher built for that, such as the standard library's default. See
[contract section 6](docs/contract.md#6-security) and the [security policy](SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
