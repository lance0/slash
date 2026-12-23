//! Fuzz input, and what it means apart from the library.

use std::net::{Ipv4Addr, Ipv6Addr};

use libfuzzer_sys::arbitrary::{self, Arbitrary};
use slash_hash::{Addr, Path, Prefix, V4Addr, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

#[derive(Arbitrary, Clone, Copy, Debug)]
pub enum Raw {
    Addr {
        v6: bool,
        bits: u128,
    },
    Prefix {
        v6: bool,
        bits: u128,
        len: u8,
    },
    Path {
        v6: bool,
        bits: u128,
        len: u8,
        id: u32,
    },
}

/// Kind, family, network bits, length and path ID.
pub type Identity = (u8, bool, u128, u8, u32);

/// Any key the library can build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Addr(Addr),
    Prefix(Prefix),
    Path(Path),
}

/// Clears host bits one at a time, so that it shares nothing with the library's mask.
fn network(mut bits: u128, len: u8, width: u8) -> u128 {
    for host in 0..width - len {
        bits &= !(1 << host);
    }
    bits
}

/// Returns the key, its network bits and its length. One length in each family is invalid:
/// the unit tests cover the rest, and most of a `u8` would be wasted input here.
fn prefix(v6: bool, bits: u128, len: u8) -> Option<(Prefix, u128, u8)> {
    let width = if v6 { 128 } else { 32 };
    let len = len % (width + 2);
    let (loose, strict) = if v6 {
        let addr = Ipv6Addr::from(bits);
        let strict = V6Prefix::strict(addr, len).map(Prefix::from);
        (V6Prefix::new(addr, len).map(Prefix::from), strict)
    } else {
        let addr = Ipv4Addr::from(bits as u32);
        let strict = V4Prefix::strict(addr, len).map(Prefix::from);
        (V4Prefix::new(addr, len).map(Prefix::from), strict)
    };
    assert_eq!(loose.is_ok(), len <= width);
    let loose = loose.ok()?;
    let bits = if v6 { bits } else { u128::from(bits as u32) };
    let network = network(bits, len, width);
    assert_eq!(strict.ok(), (bits == network).then_some(loose));
    Some((loose, network, len))
}

impl Raw {
    /// The library's key and its meaning, or nothing if the length is invalid.
    pub fn build(self) -> Option<(Key, Identity)> {
        Some(match self {
            Raw::Addr { v6: true, bits } => (
                Key::Addr(V6Addr::new(bits.into()).into()),
                (0, true, bits, 0, 0),
            ),
            Raw::Addr { v6: false, bits } => {
                let bits = bits as u32;
                (
                    Key::Addr(V4Addr::new(bits.into()).into()),
                    (0, false, bits.into(), 0, 0),
                )
            }
            Raw::Prefix { v6, bits, len } => {
                let (key, network, len) = prefix(v6, bits, len)?;
                (Key::Prefix(key), (1, v6, network, len, 0))
            }
            Raw::Path { v6, bits, len, id } => {
                let (key, network, len) = prefix(v6, bits, len)?;
                let path = match key {
                    Prefix::V4(key) => V4Path::new(key, id).into(),
                    Prefix::V6(key) => V6Path::new(key, id).into(),
                };
                (Key::Path(path), (2, v6, network, len, id))
            }
        })
    }

    /// The same input with one bit changed, because random pairs are almost never close.
    pub fn flip(mut self, bit: u8) -> Self {
        match &mut self {
            Raw::Addr { bits, .. } => *bits ^= 1 << (bit % 128),
            Raw::Prefix { bits, len, .. } => match bit {
                0..128 => *bits ^= 1 << bit,
                _ => *len ^= 1 << (bit % 8),
            },
            Raw::Path { bits, len, id, .. } => match bit {
                0..128 => *bits ^= 1 << bit,
                128..192 => *len ^= 1 << (bit % 8),
                _ => *id ^= 1 << (bit % 32),
            },
        }
        self
    }
}
