# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed
- `V6Prefix` and `V6Path` with length 64 or less now write one 16-octet hash block instead of a first word plus the address. Hash words and map iteration order change for these keys.
- `V6Addr`, and `V6Prefix` and `V6Path` with length above 64, now write one 24-octet hash block instead of a first word plus the address. Hash words and map iteration order change for these keys; on little-endian machines the `DefaultHasher` digest is unchanged.
- `V4Prefix` and `V4Path` hash words shift the IPv4 address by 8 instead of 6. Hash words change for these keys, and the aarch64 sequential IPv4 `/32` weak pattern goes away.
- `V4Path` now writes its path ID with `write_u32` instead of `write_u64`, so hashers that specialize 32-bit input do less work. The 64-bit Fx digest is unchanged.

## [0.1.0] - 2026-12-23

The first release: checked, canonical IPv6 and IPv4 keys for hash maps.

### Added
- `V6Prefix` and `V4Prefix` for networks. `new` clears host bits, `strict` refuses them, and a bad length is a `PrefixError`. One network has exactly one key.
- `V6Path` and `V4Path` for routes with an Add-Path ID. They have no padding: 21 and 9 bytes, where a network next to a `u32` takes 24 and 12.
- `V6Addr` and `V4Addr` for addresses.
- `Addr`, `Prefix` and `Path` for tables that mix both families. A table of one family takes less memory with that family's own type.
- Documented hash words for every key, with test vectors in the contract. They are the same on every platform.
- `no_std`, with no dependencies, no features and no unsafe code.

### Notes
- Requires Rust 1.88 or newer.
- Hash words may change before 1.0. Don't store them or send them to another program.
- slash adds no collision resistance of its own. Use a randomly seeded hasher, such as the standard library's default, when untrusted input chooses the keys.

[Unreleased]: https://github.com/lance0/slash/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/lance0/slash/releases/tag/v0.1.0
