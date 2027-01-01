//! What the keys feed a hasher, checked against contract section 4 and never against the
//! library's encoder.

use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};

use slash_hash::{Addr, Path, Prefix, V4Addr, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

#[derive(Debug, PartialEq)]
enum Write {
    Word(u64),
    U32(u32),
    Bytes([u8; 16]),
    Long([u8; 24]),
}
use Write::{Bytes, Long, U32, Word};

/// Captures writes. Any that the contract doesn't name is a failure.
#[derive(Default)]
struct Writes(Vec<Write>);

impl Hasher for Writes {
    fn write_u64(&mut self, word: u64) {
        self.0.push(Word(word));
    }
    fn write_u32(&mut self, word: u32) {
        self.0.push(U32(word));
    }
    fn write(&mut self, bytes: &[u8]) {
        match bytes.len() {
            16 => self
                .0
                .push(Bytes(bytes.try_into().expect("a 16-byte write"))),
            24 => self
                .0
                .push(Long(bytes.try_into().expect("a 24-byte write"))),
            _ => panic!("a 16- or 24-byte write"),
        }
    }
    fn finish(&self) -> u64 {
        panic!("keys must not call finish");
    }
}

fn writes(key: impl Hash) -> Vec<Write> {
    let mut hasher = Writes::default();
    key.hash(&mut hasher);
    hasher.0
}

#[derive(Debug, PartialEq)]
enum Decoded {
    V4Addr(Ipv4Addr),
    V6Addr(Ipv6Addr),
    V4Prefix(Ipv4Addr, u8),
    V6Prefix(Ipv6Addr, u8),
    V4Path(Ipv4Addr, u8, u32),
    V6Path(Ipv6Addr, u8, u32),
}

/// A short IPv6 block: the top 64 address bits, then the first word little-endian.
fn short_block(first: u64, addr: Ipv6Addr) -> Write {
    let octets = addr.octets();
    let mut block = [0u8; 16];
    block[..8].copy_from_slice(&octets[..8]);
    block[8..].copy_from_slice(&first.to_le_bytes());
    Bytes(block)
}

/// A long IPv6 block: the first word little-endian, then the 16 address octets.
fn long_block(first: u64, addr: Ipv6Addr) -> Write {
    let mut block = [0u8; 24];
    block[..8].copy_from_slice(&first.to_le_bytes());
    block[8..].copy_from_slice(&addr.octets());
    Long(block)
}

/// Contract section 4, read backwards. Panics on any bit the table doesn't define.
fn decode(writes: &[Write]) -> Decoded {
    let v4 = |body: u64| {
        let addr = u32::try_from(body / 256).expect("bits above the address");
        (Ipv4Addr::from(addr), (body % 256) as u8)
    };
    let len = |body: u64| u8::try_from(body).expect("bits above the length");
    if let [Bytes(block)] = writes {
        let first = u64::from_le_bytes(block[8..].try_into().unwrap());
        let body = first % (1 << 56);
        let mut octets = [0u8; 16];
        octets[..8].copy_from_slice(&block[..8]);
        let addr = Ipv6Addr::from(octets);
        return match first >> 56 {
            4 if len(body) <= 64 => Decoded::V6Prefix(addr, len(body)),
            6 if len(body % 256) <= 64 => {
                let id = u32::try_from(body / 256).expect("bits above the path ID");
                Decoded::V6Path(addr, len(body % 256), id)
            }
            _ => panic!("no such short block: {writes:x?}"),
        };
    }
    if let [Long(block)] = writes {
        let first = u64::from_le_bytes(block[..8].try_into().unwrap());
        let body = first % (1 << 56);
        let addr = Ipv6Addr::from(<[u8; 16]>::try_from(&block[8..]).unwrap());
        return match first >> 56 {
            2 if body == 0 => Decoded::V6Addr(addr),
            4 if len(body) > 64 => Decoded::V6Prefix(addr, len(body)),
            6 if len(body % 256) > 64 => {
                let id = u32::try_from(body / 256).expect("bits above the path ID");
                Decoded::V6Path(addr, len(body % 256), id)
            }
            _ => panic!("no such long block: {writes:x?}"),
        };
    }
    let Some(&Word(first)) = writes.first() else {
        panic!("no first word: {writes:x?}");
    };
    let body = first % (1 << 56);
    match (first >> 56, &writes[1..]) {
        (1, []) => Decoded::V4Addr(Ipv4Addr::from(u32::try_from(body).unwrap())),
        (3, []) => Decoded::V4Prefix(v4(body).0, v4(body).1),
        (5, &[U32(id)]) => Decoded::V4Path(v4(body).0, v4(body).1, id),
        _ => panic!("no such tag and writes: {writes:x?}"),
    }
}

fn v4(addr: &str, len: u8) -> V4Prefix {
    V4Prefix::new(addr.parse().unwrap(), len).unwrap()
}

fn v6(addr: &str, len: u8) -> V6Prefix {
    V6Prefix::new(addr.parse().unwrap(), len).unwrap()
}

#[test]
fn contract_vectors() {
    let long = |first: u64, addr: &str| long_block(first, addr.parse().unwrap());
    let short = |first: u64, addr: &str| short_block(first, addr.parse().unwrap());
    let v4_addr = V4Addr::new(Ipv4Addr::new(192, 0, 2, 1));
    let v6_addr = V6Addr::new("2001:db8::1".parse().unwrap());
    assert_eq!(writes(v4_addr), [Word(0x01000000c0000201)]);
    assert_eq!(writes(v6_addr), [long(0x0200000000000000, "2001:db8::1")]);

    assert_eq!(writes(v4("0.0.0.0", 0)), [Word(0x0300000000000000)]);
    assert_eq!(writes(v4("192.0.2.0", 24)), [Word(0x030000c000020018)]);
    assert_eq!(writes(v6("::", 0)), [short(0x0400000000000000, "::")]);
    let docs = v6("2001:db8::", 32);
    assert_eq!(writes(docs), [short(0x0400000000000020, "2001:db8::")]);
    assert_eq!(
        writes(v6("2001:db8::", 65)),
        [long(0x0400000000000041, "2001:db8::")]
    );

    let v4_path = V4Path::new(v4("192.0.2.0", 24), 7);
    assert_eq!(writes(v4_path), [Word(0x050000c000020018), U32(7)]);
    let v6_path = V6Path::new(docs, 7);
    assert_eq!(writes(v6_path), [short(0x0600000000000720, "2001:db8::")]);
    let v6_path = V6Path::new(docs, u32::MAX);
    assert_eq!(writes(v6_path), [short(0x060000ffffffff20, "2001:db8::")]);
    let long_prefix = v6("2001:db8::", 65);
    assert_eq!(
        writes(V6Path::new(long_prefix, 7)),
        [long(0x0600000000000741, "2001:db8::")]
    );
}

#[test]
fn every_v4_length_round_trips() {
    for bits in [0, u32::MAX, 0xc0a8_1234, 0x0102_0304, 0x8000_0001] {
        let addr = Ipv4Addr::from(bits);
        assert_eq!(decode(&writes(V4Addr::new(addr))), Decoded::V4Addr(addr));
        for len in 0..=32u8 {
            let host = (1u64 << (32 - len)) - 1;
            let network = Ipv4Addr::from(bits & !(host as u32));
            let key = V4Prefix::new(Ipv4Addr::from(bits), len).unwrap();
            assert_eq!(decode(&writes(key)), Decoded::V4Prefix(network, len));
            for id in [0, 1, u32::MAX] {
                let path = V4Path::new(key, id);
                assert_eq!(decode(&writes(path)), Decoded::V4Path(network, len, id));
            }
        }
    }
}

#[test]
fn every_v6_length_round_trips() {
    let mixed = 0x2001_0db8_1234_5678_9abc_def0_1357_9bdf;
    for bits in [0, u128::MAX, mixed, !mixed, 1 << 127 | 1] {
        let addr = Ipv6Addr::from(bits);
        assert_eq!(decode(&writes(V6Addr::new(addr))), Decoded::V6Addr(addr));
        for len in 0..=128u8 {
            let host = (0..128 - len).fold(0u128, |mask, bit| mask | 1 << bit);
            let network = Ipv6Addr::from(bits & !host);
            let key = V6Prefix::new(Ipv6Addr::from(bits), len).unwrap();
            assert_eq!(decode(&writes(key)), Decoded::V6Prefix(network, len));
            for id in [0, 1, u32::MAX] {
                let path = V6Path::new(key, id);
                assert_eq!(decode(&writes(path)), Decoded::V6Path(network, len, id));
            }
        }
    }
}

#[test]
fn enums_write_what_the_key_inside_writes() {
    let (net4, net6) = (v4("192.0.2.0", 24), v6("2001:db8::", 32));
    let (addr4, addr6) = (V4Addr::new(net4.addr()), V6Addr::new(net6.addr()));
    let (path4, path6) = (V4Path::new(net4, 7), V6Path::new(net6, 7));
    assert_eq!(writes(Addr::from(addr4)), writes(addr4));
    assert_eq!(writes(Addr::from(addr6)), writes(addr6));
    assert_eq!(writes(Prefix::from(net4)), writes(net4));
    assert_eq!(writes(Prefix::from(net6)), writes(net6));
    assert_eq!(writes(Path::from(path4)), writes(path4));
    assert_eq!(writes(Path::from(path6)), writes(path6));
}
