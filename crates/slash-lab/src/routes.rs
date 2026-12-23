//! Seeded synthetic keys: the structured and hostile sets of design section 4.

use std::net::{Ipv4Addr, Ipv6Addr};

use slash_hash::{Addr, Path, Prefix, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

/// Enough keys to fill the largest table and still have some left to look up as misses.
/// A run of IPv4 /16s is shorter, because only 65,536 exist.
const RUN: u32 = 80 * 1024;

/// SplitMix64, seeded so that every run repeats.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn v4(&mut self) -> u32 {
        self.next() as u32
    }

    fn v6(&mut self) -> u128 {
        u128::from(self.next()) << 64 | u128::from(self.next())
    }
}

/// Any slash key. The baselines are built from the same ones.
#[derive(Clone, Copy)]
pub enum Key {
    Addr(Addr),
    Prefix(Prefix),
    Path(Path),
}

/// One structured set. `keys` builds it from a random starting address.
pub struct Set {
    pub name: &'static str,
    pub len: u8,
    pub keys: fn(&mut Random, u8) -> Vec<Key>,
}

/// Every structured set except the public routing table.
pub fn structured() -> Vec<Set> {
    let set = |name, len, keys| Set { name, len, keys };
    let mut sets = Vec::new();
    for len in [20, 24, 29, 32, 36, 40, 44, 48, 56, 64, 96, 128] {
        sets.push(set("sequential IPv6 networks", len, v6_run));
    }
    for len in [16, 20, 24, 32] {
        sets.push(set("sequential IPv4 networks", len, v4_run));
    }
    sets.extend([
        set("sequential IPv6 addresses", 128, v6_addresses),
        set("sequential IPv4 addresses", 32, v4_addresses),
        set("one IPv6 prefix, many paths", 48, v6_one_prefix),
        set("one IPv4 prefix, many paths", 24, v4_one_prefix),
        set("IPv6 prefixes, 64 paths each", 48, v6_many_prefixes),
        set("IPv4 prefixes, 64 paths each", 24, v4_many_prefixes),
        set("one IPv6 address, every length", 128, v6_every_length),
        set("one IPv4 address, every length", 32, v4_every_length),
    ]);
    sets
}

/// The set that an IPv6 address written as two plain words must fail.
pub fn v6_twenties() -> Set {
    Set {
        name: "sequential IPv6 networks",
        len: 20,
        keys: v6_run,
    }
}

/// `count` consecutive networks. The run wraps at the end of the address space.
pub fn v6_networks(start: u128, len: u8, count: u32) -> impl Iterator<Item = V6Prefix> {
    let host_bits = 128 - u32::from(len);
    let first = start >> host_bits;
    (0..count).map(move |i| v6(first.wrapping_add(i.into()) << host_bits, len))
}

/// `count` consecutive networks. The run wraps at the end of the address space.
pub fn v4_networks(start: u32, len: u8, count: u32) -> impl Iterator<Item = V4Prefix> {
    let host_bits = 32 - u32::from(len);
    let first = start >> host_bits;
    (0..count).map(move |i| v4(first.wrapping_add(i) << host_bits, len))
}

/// Addresses built to share one Fx digest: the lower half cancels Fx's public constant.
pub fn hostile() -> impl Iterator<Item = V6Addr> {
    let network = 0x2001_0db8_0000_0000;
    (0..4096).map(move |i| {
        V6Addr::new(Ipv6Addr::from_bits(
            (network + i) << 64 | 0x4473_7003_2e8a_1913,
        ))
    })
}

fn v6(addr: u128, len: u8) -> V6Prefix {
    V6Prefix::new(Ipv6Addr::from_bits(addr), len).expect("a valid IPv6 length")
}

fn v4(addr: u32, len: u8) -> V4Prefix {
    V4Prefix::new(Ipv4Addr::from_bits(addr), len).expect("a valid IPv4 length")
}

fn v6_run(random: &mut Random, len: u8) -> Vec<Key> {
    v6_networks(random.v6(), len, RUN)
        .map(|prefix| Key::Prefix(prefix.into()))
        .collect()
}

fn v4_run(random: &mut Random, len: u8) -> Vec<Key> {
    v4_networks(random.v4(), len, RUN.min(1 << len.min(31)))
        .map(|prefix| Key::Prefix(prefix.into()))
        .collect()
}

fn v6_addresses(random: &mut Random, len: u8) -> Vec<Key> {
    v6_networks(random.v6(), len, RUN)
        .map(|prefix| Key::Addr(Addr::V6(prefix.addr().into())))
        .collect()
}

fn v4_addresses(random: &mut Random, len: u8) -> Vec<Key> {
    v4_networks(random.v4(), len, RUN)
        .map(|prefix| Key::Addr(Addr::V4(prefix.addr().into())))
        .collect()
}

fn v6_one_prefix(random: &mut Random, len: u8) -> Vec<Key> {
    let prefix = v6(random.v6(), len);
    (0..RUN)
        .map(|id| Key::Path(V6Path::new(prefix, id).into()))
        .collect()
}

fn v4_one_prefix(random: &mut Random, len: u8) -> Vec<Key> {
    let prefix = v4(random.v4(), len);
    (0..RUN)
        .map(|id| Key::Path(V4Path::new(prefix, id).into()))
        .collect()
}

fn v6_many_prefixes(random: &mut Random, len: u8) -> Vec<Key> {
    v6_networks(random.v6(), len, RUN / 64)
        .flat_map(|prefix| (0..64).map(move |id| Key::Path(V6Path::new(prefix, id).into())))
        .collect()
}

fn v4_many_prefixes(random: &mut Random, len: u8) -> Vec<Key> {
    v4_networks(random.v4(), len, RUN / 64)
        .flat_map(|prefix| (0..64).map(move |id| Key::Path(V4Path::new(prefix, id).into())))
        .collect()
}

fn v6_every_length(random: &mut Random, longest: u8) -> Vec<Key> {
    let addr = random.v6();
    (0..=longest)
        .map(|len| Key::Prefix(v6(addr, len).into()))
        .collect()
}

fn v4_every_length(random: &mut Random, longest: u8) -> Vec<Key> {
    let addr = random.v4();
    (0..=longest)
        .map(|len| Key::Prefix(v4(addr, len).into()))
        .collect()
}
