//! The hash words, checked against contract section 4 and never against the library's encoder.

use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};

use slash_hash::{V4Prefix, V6Prefix};

/// Captures words. Anything but `write_u64` is a contract violation.
#[derive(Default)]
struct Words(Vec<u64>);

impl Hasher for Words {
    fn write_u64(&mut self, word: u64) {
        self.0.push(word);
    }
    fn write(&mut self, _: &[u8]) {
        panic!("keys must only call write_u64");
    }
    fn finish(&self) -> u64 {
        panic!("keys must not call finish");
    }
}

fn words(key: impl Hash) -> Vec<u64> {
    let mut hasher = Words::default();
    key.hash(&mut hasher);
    hasher.0
}

#[derive(Debug, PartialEq)]
enum Decoded {
    V4Prefix(Ipv4Addr, u8),
    V6Prefix(Ipv6Addr, u8),
}

/// Contract section 4, read backwards. Panics on any bit the table doesn't define.
fn decode(words: &[u64]) -> Decoded {
    let unfold = |w: u64| {
        let high = w >> 32;
        high << 32 | (w & 0xffff_ffff) ^ high
    };
    match (words[0] >> 56, words) {
        (3, &[first]) => {
            let body = first - (3 << 56);
            let addr = u32::try_from(body / 64).expect("bits above the address");
            Decoded::V4Prefix(Ipv4Addr::from(addr), (body % 64) as u8)
        }
        (4, &[first, hi, lo]) => {
            let len = u8::try_from(first - (4 << 56)).expect("bits above the length");
            let addr = u128::from(unfold(hi)) << 64 | u128::from(unfold(lo));
            Decoded::V6Prefix(Ipv6Addr::from(addr), len)
        }
        _ => panic!("no such tag and word count: {words:x?}"),
    }
}

fn v4(addr: &str, len: u8) -> V4Prefix {
    V4Prefix::new(addr.parse().unwrap(), len).unwrap()
}

fn v6(addr: &str, len: u8) -> V6Prefix {
    V6Prefix::new(addr.parse().unwrap(), len).unwrap()
}

#[test]
fn spec_vectors() {
    assert_eq!(words(v4("0.0.0.0", 0)), [0x0300000000000000]);
    assert_eq!(words(v4("192.0.2.0", 24)), [0x0300003000008018]);
    assert_eq!(words(v6("::", 0)), [0x0400000000000000, 0, 0]);
    assert_eq!(
        words(v6("2001:db8::", 32)),
        [0x0400000000000020, 0x20010db820010db8, 0]
    );
}

#[test]
fn every_v4_length_round_trips() {
    for bits in [0, u32::MAX, 0xc0a8_1234, 0x0102_0304, 0x8000_0001] {
        for len in 0..=32u8 {
            let host = (1u64 << (32 - len)) - 1;
            let network = Ipv4Addr::from(bits & !(host as u32));
            let key = V4Prefix::new(Ipv4Addr::from(bits), len).unwrap();
            assert_eq!(decode(&words(key)), Decoded::V4Prefix(network, len));
        }
    }
}

#[test]
fn every_v6_length_round_trips() {
    let mixed = 0x2001_0db8_1234_5678_9abc_def0_1357_9bdf;
    for bits in [0, u128::MAX, mixed, !mixed, 1 << 127 | 1] {
        for len in 0..=128u8 {
            let host = (0..128 - len).fold(0u128, |mask, bit| mask | 1 << bit);
            let network = Ipv6Addr::from(bits & !host);
            let key = V6Prefix::new(Ipv6Addr::from(bits), len).unwrap();
            assert_eq!(decode(&words(key)), Decoded::V6Prefix(network, len));
        }
    }
}
