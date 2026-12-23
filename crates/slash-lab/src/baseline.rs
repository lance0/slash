//! What people use today, built from slash keys so that every arm holds the same networks.

use std::hash::{BuildHasher, Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};

use ipnet::{Ipv4Net, Ipv6Net};
use slash_hash::{Addr, Path, Prefix, V4Prefix, V6Prefix};

use crate::routes::Key;

pub fn v6_tuple(prefix: V6Prefix) -> (Ipv6Addr, u8) {
    (prefix.addr(), prefix.prefix_len())
}

pub fn v4_tuple(prefix: V4Prefix) -> (Ipv4Addr, u8) {
    (prefix.addr(), prefix.prefix_len())
}

pub fn v6_net(prefix: V6Prefix) -> Ipv6Net {
    Ipv6Net::new_assert(prefix.addr(), prefix.prefix_len())
}

pub fn v4_net(prefix: V4Prefix) -> Ipv4Net {
    Ipv4Net::new_assert(prefix.addr(), prefix.prefix_len())
}

/// The digest of a slash key.
pub fn slash(hasher: &impl BuildHasher, key: Key) -> u64 {
    match key {
        Key::Addr(addr) => hasher.hash_one(addr),
        Key::Prefix(prefix) => hasher.hash_one(prefix),
        Key::Path(path) => hasher.hash_one(path),
    }
}

/// The digest of a bare address, `(address, length)` or `(address, length, path ID)`.
pub fn tuple(hasher: &impl BuildHasher, key: Key) -> u64 {
    match key {
        Key::Addr(Addr::V4(addr)) => hasher.hash_one(addr.addr()),
        Key::Addr(Addr::V6(addr)) => hasher.hash_one(addr.addr()),
        Key::Prefix(Prefix::V4(prefix)) => hasher.hash_one(v4_tuple(prefix)),
        Key::Prefix(Prefix::V6(prefix)) => hasher.hash_one(v6_tuple(prefix)),
        Key::Path(Path::V4(path)) => hasher.hash_one((v4_tuple(path.prefix()), path.path_id())),
        Key::Path(Path::V6(path)) => hasher.hash_one((v6_tuple(path.prefix()), path.path_id())),
    }
}

/// The digest of an `ipnet` network, alone or with a path ID. `ipnet` has no address type,
/// so an address is a full-length network.
pub fn ipnet(hasher: &impl BuildHasher, key: Key) -> u64 {
    match key {
        Key::Addr(Addr::V4(addr)) => hasher.hash_one(Ipv4Net::from(addr.addr())),
        Key::Addr(Addr::V6(addr)) => hasher.hash_one(Ipv6Net::from(addr.addr())),
        Key::Prefix(Prefix::V4(prefix)) => hasher.hash_one(v4_net(prefix)),
        Key::Prefix(Prefix::V6(prefix)) => hasher.hash_one(v6_net(prefix)),
        Key::Path(Path::V4(path)) => hasher.hash_one((v4_net(path.prefix()), path.path_id())),
        Key::Path(Path::V6(path)) => hasher.hash_one((v6_net(path.prefix()), path.path_id())),
    }
}

/// A `V6Prefix` that writes its address as two plain `u64` words. It must fail the spread
/// limits, which proves that they can fail.
struct PlainWords(V6Prefix);

impl Hash for PlainWords {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let addr = self.0.addr().to_bits();
        state.write_u64(4 << 56 | u64::from(self.0.prefix_len()));
        state.write_u64((addr >> 64) as u64);
        state.write_u64(addr as u64);
    }
}

/// The digest of an IPv6 prefix written as plain words.
pub fn plain_words(hasher: &impl BuildHasher, key: Key) -> u64 {
    match key {
        Key::Prefix(Prefix::V6(prefix)) => hasher.hash_one(PlainWords(prefix)),
        _ => unreachable!("plain words are only for IPv6 prefixes"),
    }
}
