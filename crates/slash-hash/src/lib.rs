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

/// Compiles and runs the README example with the doc tests.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;
