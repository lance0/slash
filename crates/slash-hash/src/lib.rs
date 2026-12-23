//! Checked, canonical IPv6 and IPv4 keys for hash maps.
//!
//! A key that exists is valid, and one network has exactly one key. Keys use ordinary
//! `Hash` and `Eq`, so they work in any map with any hasher.
//!
//! ```
//! use std::collections::HashMap;
//! use slash_hash::V6Prefix;
//!
//! // Count requests per IPv6 customer network. Host bits are cleared for you.
//! let mut hits: HashMap<V6Prefix, u32> = HashMap::new();
//! for client in ["2001:db8::1", "2001:db8::2"] {
//!     *hits.entry(V6Prefix::new(client.parse()?, 64)?).or_default() += 1;
//! }
//! assert_eq!(hits[&V6Prefix::new("2001:db8::".parse()?, 64)?], 2);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Which key to use
//!
//! | You look up | One family | Both families in one table |
//! |---|---|---|
//! | Addresses | [`V6Addr`], [`V4Addr`] | [`Addr`] |
//! | Networks | [`V6Prefix`], [`V4Prefix`] | [`Prefix`] |
//! | Routes with a path ID (Add-Path) | [`V6Path`], [`V4Path`] | [`Path`] |
//!
//! Prefer one table per family. [`Addr`], [`Prefix`] and [`Path`] are as large as their
//! IPv6 side, so IPv4 entries take far more memory in them.
//!
//! Build a prefix with `new` for received routes, which clears the host bits. Use `strict`
//! for config, where host bits are probably a typo.
//!
//! # Hash words
//!
//! What each key feeds a hasher is
//! [documented](https://github.com/lance0/slash/blob/main/docs/contract.md#4-hash-encoding)
//! and tested. It is not a storage or wire format, and it may change before 1.0.
//!
//! # Security
//!
//! slash provides no additional collision-resistance guarantee; security depends on the
//! chosen hasher and workload. If someone you don't trust can choose the keys, use a
//! randomly seeded hasher built for that, such as the standard library's default.

#![no_std]

mod encode;
mod error;
mod key;

pub use error::PrefixError;
pub use key::{Addr, Path, Prefix, V4Addr, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

/// Compiles and runs the README examples with the doc tests.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;
