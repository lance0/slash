//! Kani proofs about the Rust code, over every address, length and path ID.
//! Run them with `just kani`. Without Kani this file is empty.
#![cfg(kani)]

use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};

use slash_hash::{Path, V4Addr, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

/// The writes of one key in fixed storage, each with its size.
#[derive(Default, PartialEq)]
struct Writes {
    seen: [(usize, u128, u128); 3],
    count: usize,
}

impl Writes {
    fn push(&mut self, size: usize, value: u128, extra: u128) {
        self.seen[self.count] = (size, value, extra);
        self.count += 1;
    }
}

impl Hasher for Writes {
    fn write(&mut self, bytes: &[u8]) {
        match bytes.len() {
            16 => self.push(16, u128::from_be_bytes(bytes.try_into().unwrap()), 0),
            24 => {
                let first = u64::from_le_bytes(bytes[..8].try_into().unwrap());
                let addr = u128::from_be_bytes(bytes[8..].try_into().unwrap());
                self.push(24, addr, first.into());
            }
            _ => unreachable!("a 16- or 24-byte write"),
        }
    }
    fn write_u64(&mut self, word: u64) {
        self.push(8, word.into(), 0);
    }
    fn write_u32(&mut self, word: u32) {
        self.push(4, word.into(), 0);
    }
    fn finish(&self) -> u64 {
        unreachable!()
    }
}

fn writes(key: impl Hash) -> Writes {
    let mut writes = Writes::default();
    key.hash(&mut writes);
    writes
}

fn any_v4() -> V4Prefix {
    let len = kani::any();
    kani::assume(len <= 32);
    V4Prefix::new(Ipv4Addr::from(kani::any::<u32>()), len).unwrap()
}

fn any_v6() -> V6Prefix {
    let len = kani::any();
    kani::assume(len <= 128);
    V6Prefix::new(Ipv6Addr::from(kani::any::<u128>()), len).unwrap()
}

#[kani::proof]
fn v4_constructors_agree_with_the_contract() {
    let (bits, len): (u32, u8) = (kani::any(), kani::any());
    let new = V4Prefix::new(bits.into(), len);
    let strict = V4Prefix::strict(bits.into(), len);
    assert_eq!(new.is_ok(), len <= 32);
    let Ok(key) = new else {
        return assert!(strict.is_err());
    };
    let host = ((1u64 << (32 - len)) - 1) as u32;
    assert_eq!(
        (u32::from(key.addr()), key.prefix_len()),
        (bits & !host, len)
    );
    assert_eq!(strict.is_ok(), bits & host == 0);
}

#[kani::proof]
fn v6_constructors_agree_with_the_contract() {
    let (bits, len): (u128, u8) = (kani::any(), kani::any());
    let new = V6Prefix::new(bits.into(), len);
    let strict = V6Prefix::strict(bits.into(), len);
    assert_eq!(new.is_ok(), len <= 128);
    let Ok(key) = new else {
        return assert!(strict.is_err());
    };
    let host = if len == 0 {
        u128::MAX
    } else {
        (1 << (128 - len)) - 1
    };
    assert_eq!(
        (u128::from(key.addr()), key.prefix_len()),
        (bits & !host, len)
    );
    assert_eq!(strict.is_ok(), bits & host == 0);
}

#[kani::proof]
fn addresses_are_equal_when_their_writes_are() {
    let (a, b): (u32, u32) = (kani::any(), kani::any());
    let (j, k) = (V4Addr::new(a.into()), V4Addr::new(b.into()));
    assert_eq!(j == k, a == b);
    assert_eq!(writes(j) == writes(k), a == b);
    let (a, b): (u128, u128) = (kani::any(), kani::any());
    let (j, k) = (V6Addr::new(a.into()), V6Addr::new(b.into()));
    assert_eq!(j == k, a == b);
    assert_eq!(writes(j) == writes(k), a == b);
}

#[kani::proof]
fn prefixes_are_equal_when_their_writes_are() {
    let (j, k) = (any_v4(), any_v4());
    let same = j.addr() == k.addr() && j.prefix_len() == k.prefix_len();
    assert_eq!(j == k, same);
    assert_eq!(writes(j) == writes(k), same);
    let (j, k) = (any_v6(), any_v6());
    let same = j.addr() == k.addr() && j.prefix_len() == k.prefix_len();
    assert_eq!(j == k, same);
    assert_eq!(writes(j) == writes(k), same);
}

/// Both families at once, through the enum.
#[kani::proof]
fn paths_are_equal_when_their_writes_are() {
    let any = || -> Path {
        if kani::any() {
            V4Path::new(any_v4(), kani::any()).into()
        } else {
            V6Path::new(any_v6(), kani::any()).into()
        }
    };
    let (j, k) = (any(), any());
    let same = match (j, k) {
        (Path::V4(j), Path::V4(k)) => j.prefix() == k.prefix() && j.path_id() == k.path_id(),
        (Path::V6(j), Path::V6(k)) => j.prefix() == k.prefix() && j.path_id() == k.path_id(),
        _ => false,
    };
    assert_eq!(j == k, same);
    assert_eq!(writes(j) == writes(k), same);
}
