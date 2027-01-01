use core::fmt;
use core::hash::{Hash, Hasher};
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::encode::{self, head};
use crate::error::PrefixError;

// Contract section 2 promises these sizes. `repr(C)` fixes the layout, and
// these catch a change to it.
const _: () = {
    assert!(size_of::<V6Addr>() == 16 && align_of::<V6Addr>() == 1);
    assert!(size_of::<V4Addr>() == 4 && align_of::<V4Addr>() == 1);
    assert!(size_of::<V6Prefix>() == 17 && align_of::<V6Prefix>() == 1);
    assert!(size_of::<V4Prefix>() == 5 && align_of::<V4Prefix>() == 1);
    assert!(size_of::<V6Path>() == 21 && align_of::<V6Path>() == 1);
    assert!(size_of::<V4Path>() == 9 && align_of::<V4Path>() == 1);
    assert!(size_of::<Addr>() == 17 && align_of::<Addr>() == 1);
    assert!(size_of::<Prefix>() == 18 && align_of::<Prefix>() == 1);
    assert!(size_of::<Path>() == 22 && align_of::<Path>() == 1);
};

/// `Debug` prints the same text as `Display`.
macro_rules! debug_as_display {
    ($($key:ident)*) => {$(
        impl fmt::Debug for $key {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}
debug_as_display!(V6Addr V4Addr V6Prefix V4Prefix V6Path V4Path Addr Prefix Path);

/// An IPv6 address.
///
/// Link-local addresses are not unique across interfaces. Use `(interface, V6Addr)` for
/// those.
///
/// ```
/// use slash_hash::V6Addr;
/// use std::collections::HashSet;
///
/// let mut seen = HashSet::new();
/// assert!(seen.insert(V6Addr::new("2001:db8::1".parse()?)));
/// assert!(!seen.insert(V6Addr::new("2001:db8:0::1".parse()?)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct V6Addr([u8; 16]);

impl V6Addr {
    /// Builds a key from an address.
    pub const fn new(addr: Ipv6Addr) -> Self {
        Self(addr.octets())
    }

    /// The address.
    pub const fn addr(self) -> Ipv6Addr {
        Ipv6Addr::from_bits(u128::from_be_bytes(self.0))
    }
}

impl From<Ipv6Addr> for V6Addr {
    fn from(addr: Ipv6Addr) -> Self {
        Self::new(addr)
    }
}

impl Hash for V6Addr {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        encode::write_v6(state, head(encode::V6_ADDR, 0), &self.0);
    }
}

impl fmt::Display for V6Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.addr().fmt(f)
    }
}

/// An IPv4 address.
///
/// ```
/// use slash_hash::V4Addr;
/// use std::collections::HashMap;
///
/// let mut names = HashMap::new();
/// names.insert(V4Addr::new("192.0.2.1".parse()?), "router");
/// assert_eq!(names[&V4Addr::new("192.0.2.1".parse()?)], "router");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct V4Addr([u8; 4]);

impl V4Addr {
    /// Builds a key from an address.
    pub const fn new(addr: Ipv4Addr) -> Self {
        Self(addr.octets())
    }

    /// The address.
    pub const fn addr(self) -> Ipv4Addr {
        Ipv4Addr::from_bits(u32::from_be_bytes(self.0))
    }
}

impl From<Ipv4Addr> for V4Addr {
    fn from(addr: Ipv4Addr) -> Self {
        Self::new(addr)
    }
}

impl Hash for V4Addr {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(head(encode::V4_ADDR, u64::from(u32::from_be_bytes(self.0))));
    }
}

impl fmt::Display for V4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.addr().fmt(f)
    }
}

/// An IPv6 network: an address with its host bits cleared, and a length from 0 to 128.
///
/// An IPv4-mapped address such as `::ffff:192.0.2.1` stays IPv6. If your input mixes
/// both forms, call [`IpAddr::to_canonical`](core::net::IpAddr::to_canonical) first.
///
/// ```
/// use slash_hash::{PrefixError, V6Prefix};
///
/// // Two addresses in one network give one key.
/// let key = V6Prefix::new("2001:db8::1".parse()?, 64)?;
/// assert_eq!(key, V6Prefix::new("2001:db8::2".parse()?, 64)?);
/// assert_eq!(key.to_string(), "2001:db8::/64");
///
/// // `strict` refuses host bits, which are probably a typo in a config file.
/// let typo = V6Prefix::strict("2001:db8::1".parse()?, 64);
/// assert_eq!(typo, Err(PrefixError::HostBitsSet));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct V6Prefix {
    addr: [u8; 16],
    len: u8,
}

impl V6Prefix {
    /// Builds a prefix and clears the host bits.
    ///
    /// # Errors
    ///
    /// [`PrefixError::LengthOutOfRange`] if `len` is over 128.
    pub const fn new(addr: Ipv6Addr, len: u8) -> Result<Self, PrefixError> {
        if len > 128 {
            return Err(PrefixError::LengthOutOfRange { len, max: 128 });
        }
        let mask = u128::MAX.unbounded_shl(128 - len as u32);
        let addr = (addr.to_bits() & mask).to_be_bytes();
        Ok(Self { addr, len })
    }

    /// Builds a prefix, and refuses an address with host bits set.
    ///
    /// # Errors
    ///
    /// [`PrefixError::LengthOutOfRange`] if `len` is over 128, otherwise
    /// [`PrefixError::HostBitsSet`] if `addr` has bits set past `len`.
    pub const fn strict(addr: Ipv6Addr, len: u8) -> Result<Self, PrefixError> {
        match Self::new(addr, len) {
            Ok(key) if key.addr().to_bits() != addr.to_bits() => Err(PrefixError::HostBitsSet),
            result => result,
        }
    }

    /// The network address.
    pub const fn addr(self) -> Ipv6Addr {
        Ipv6Addr::from_bits(u128::from_be_bytes(self.addr))
    }

    /// The prefix length.
    pub const fn prefix_len(self) -> u8 {
        self.len
    }
}

impl Hash for V6Prefix {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let first = head(encode::V6_PREFIX, u64::from(self.len));
        if self.len <= 64 {
            encode::write_v6_short(state, first, &self.addr);
        } else {
            encode::keep_long_arm_separate();
            encode::write_v6(state, first, &self.addr);
        }
    }
}

impl fmt::Display for V6Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr(), self.len)
    }
}

/// An IPv4 network: an address with its host bits cleared, and a length from 0 to 32.
///
/// ```
/// use slash_hash::{PrefixError, V4Prefix};
///
/// let key = V4Prefix::new("192.0.2.1".parse()?, 24)?;
/// assert_eq!(key, V4Prefix::new("192.0.2.0".parse()?, 24)?);
///
/// // A bad length is an error. It is never clamped.
/// let bad = V4Prefix::new("192.0.2.0".parse()?, 33);
/// assert_eq!(bad, Err(PrefixError::LengthOutOfRange { len: 33, max: 32 }));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct V4Prefix {
    addr: [u8; 4],
    len: u8,
}

impl V4Prefix {
    /// Builds a prefix and clears the host bits.
    ///
    /// # Errors
    ///
    /// [`PrefixError::LengthOutOfRange`] if `len` is over 32.
    pub const fn new(addr: Ipv4Addr, len: u8) -> Result<Self, PrefixError> {
        if len > 32 {
            return Err(PrefixError::LengthOutOfRange { len, max: 32 });
        }
        let mask = u32::MAX.unbounded_shl(32 - len as u32);
        let addr = (addr.to_bits() & mask).to_be_bytes();
        Ok(Self { addr, len })
    }

    /// Builds a prefix, and refuses an address with host bits set.
    ///
    /// # Errors
    ///
    /// [`PrefixError::LengthOutOfRange`] if `len` is over 32, otherwise
    /// [`PrefixError::HostBitsSet`] if `addr` has bits set past `len`.
    pub const fn strict(addr: Ipv4Addr, len: u8) -> Result<Self, PrefixError> {
        match Self::new(addr, len) {
            Ok(key) if key.addr().to_bits() != addr.to_bits() => Err(PrefixError::HostBitsSet),
            result => result,
        }
    }

    /// The network address.
    pub const fn addr(self) -> Ipv4Addr {
        Ipv4Addr::from_bits(u32::from_be_bytes(self.addr))
    }

    /// The prefix length.
    pub const fn prefix_len(self) -> u8 {
        self.len
    }
}

impl V4Prefix {
    /// The address and length, which take 40 bits.
    fn payload(self) -> u64 {
        u64::from(u32::from_be_bytes(self.addr)) << 8 | u64::from(self.len)
    }
}

impl Hash for V4Prefix {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(head(encode::V4_PREFIX, self.payload()));
    }
}

impl fmt::Display for V4Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr(), self.len)
    }
}

/// An IPv6 route: a prefix and the path ID its sender chose (RFC 7911).
///
/// Path IDs are only unique per sender. A table that holds more than one peer needs the
/// peer in the key: `(peer, V6Path)`. "No path ID" is a [`V6Prefix`] and not path ID zero.
///
/// ```
/// use slash_hash::{V6Path, V6Prefix};
/// use std::collections::HashMap;
///
/// // Two routes to one network, from one peer.
/// let network = V6Prefix::new("2001:db8::".parse()?, 32)?;
/// let mut next_hops = HashMap::new();
/// next_hops.insert(V6Path::new(network, 1), "fe80::1");
/// next_hops.insert(V6Path::new(network, 2), "fe80::2");
/// assert_eq!(next_hops[&V6Path::new(network, 2)], "fe80::2");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct V6Path {
    len: u8,
    path_id: [u8; 4],
    addr: [u8; 16],
}

impl V6Path {
    /// Builds a route key. Any path ID is valid, zero included.
    pub const fn new(prefix: V6Prefix, path_id: u32) -> Self {
        Self {
            len: prefix.len,
            path_id: path_id.to_be_bytes(),
            addr: prefix.addr,
        }
    }

    /// The prefix.
    pub const fn prefix(self) -> V6Prefix {
        V6Prefix {
            addr: self.addr,
            len: self.len,
        }
    }

    /// The path ID.
    pub const fn path_id(self) -> u32 {
        u32::from_be_bytes(self.path_id)
    }
}

impl V6Path {
    /// Compares the prefix and path ID as packed words. The first three address octets
    /// overlap `head` and `hi`, so three words cover all 21 bytes.
    #[inline(always)]
    fn packed_eq(&self, other: &Self) -> bool {
        let a = &self.addr;
        let b = &other.addr;
        let hi = |x: &[u8; 16]| u64::from_ne_bytes(x[..8].try_into().unwrap());
        let lo = |x: &[u8; 16]| u64::from_ne_bytes(x[8..].try_into().unwrap());
        let head = |x: &[u8; 16], len: u8, id: &[u8; 4]| {
            u64::from_ne_bytes([len, id[0], id[1], id[2], id[3], x[0], x[1], x[2]])
        };
        (hi(a) == hi(b))
            & (lo(a) == lo(b))
            & (head(a, self.len, &self.path_id) == head(b, other.len, &other.path_id))
    }
}

impl Hash for V6Path {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let payload = u64::from(self.path_id()) << 8 | u64::from(self.len);
        let first = head(encode::V6_PATH, payload);
        if self.len <= 64 {
            encode::write_v6_short(state, first, &self.addr);
        } else {
            encode::keep_long_arm_separate();
            encode::write_v6(state, first, &self.addr);
        }
    }
}

impl fmt::Display for V6Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} path {}", self.prefix(), self.path_id())
    }
}

/// An IPv4 route: a prefix and the path ID its sender chose (RFC 7911).
///
/// Path IDs are only unique per sender. A table that holds more than one peer needs the
/// peer in the key: `(peer, V4Path)`. "No path ID" is a [`V4Prefix`] and not path ID zero.
///
/// ```
/// use slash_hash::{V4Path, V4Prefix};
///
/// let network = V4Prefix::new("192.0.2.0".parse()?, 24)?;
/// let route = V4Path::new(network, 7);
/// assert_eq!(route.prefix(), network);
/// assert_eq!(route.path_id(), 7);
/// assert_eq!(size_of::<V4Path>(), 9);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct V4Path {
    len: u8,
    path_id: [u8; 4],
    addr: [u8; 4],
}

impl V4Path {
    /// Builds a route key. Any path ID is valid, zero included.
    pub const fn new(prefix: V4Prefix, path_id: u32) -> Self {
        Self {
            len: prefix.len,
            path_id: path_id.to_be_bytes(),
            addr: prefix.addr,
        }
    }

    /// The prefix.
    pub const fn prefix(self) -> V4Prefix {
        V4Prefix {
            addr: self.addr,
            len: self.len,
        }
    }

    /// The path ID.
    pub const fn path_id(self) -> u32 {
        u32::from_be_bytes(self.path_id)
    }
}

impl V4Path {
    /// The nine bytes have no padding: eight in one word, and the last address octet.
    #[inline(always)]
    fn packed_eq(&self, other: &Self) -> bool {
        let head = |addr: &[u8; 4], len: u8, id: &[u8; 4]| {
            u64::from_ne_bytes([len, id[0], id[1], id[2], id[3], addr[0], addr[1], addr[2]])
        };
        (head(&self.addr, self.len, &self.path_id) == head(&other.addr, other.len, &other.path_id))
            & (self.addr[3] == other.addr[3])
    }
}

impl Hash for V4Path {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let payload = u64::from(u32::from_be_bytes(self.addr)) << 8 | u64::from(self.len);
        state.write_u64(head(encode::V4_PATH, payload));
        state.write_u32(self.path_id());
    }
}

impl fmt::Display for V4Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} path {}", self.prefix(), self.path_id())
    }
}

/// A key of either family. `Hash` is written by hand because a derived one would also
/// hash the discriminant, and the key inside already writes its own tag. `Path` also
/// writes `PartialEq` by hand so that each arm compares packed words.
macro_rules! either_family {
    ($(#[$doc:meta])* $name:ident, $v4:ident, $v6:ident) => {
        either_family!(@base $(#[$doc])* $name, $v4, $v6, #[derive(PartialEq)]);
    };
    ($(#[$doc:meta])* $name:ident, $v4:ident, $v6:ident, packed_eq) => {
        either_family!(@base $(#[$doc])* $name, $v4, $v6,);
        impl PartialEq for $name {
            #[inline]
            fn eq(&self, other: &Self) -> bool {
                match (self, other) {
                    (Self::V4(a), Self::V4(b)) => a.packed_eq(b),
                    (Self::V6(a), Self::V6(b)) => a.packed_eq(b),
                    _ => false,
                }
            }
        }
    };
    (@base $(#[$doc:meta])* $name:ident, $v4:ident, $v6:ident, $($extra:tt)*) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Eq)]
        $($extra)*
        #[repr(u8)]
        pub enum $name {
            /// IPv4.
            V4($v4) = 4,
            /// IPv6.
            V6($v6) = 6,
        }

        impl From<$v4> for $name {
            fn from(key: $v4) -> Self {
                Self::V4(key)
            }
        }

        impl From<$v6> for $name {
            fn from(key: $v6) -> Self {
                Self::V6(key)
            }
        }

        impl Hash for $name {
            #[inline(always)]
            fn hash<H: Hasher>(&self, state: &mut H) {
                match self {
                    Self::V4(key) => key.hash(state),
                    Self::V6(key) => key.hash(state),
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    Self::V4(key) => key.fmt(f),
                    Self::V6(key) => key.fmt(f),
                }
            }
        }
    };
}

either_family!(
    /// An address of either family.
    ///
    /// It is as large as its IPv6 side. A table that holds one family should use that
    /// family's type.
    ///
    /// ```
    /// use slash_hash::Addr;
    /// use std::net::IpAddr;
    ///
    /// // `to_canonical` turns an IPv4-mapped IPv6 address into plain IPv4.
    /// let client: IpAddr = "::ffff:192.0.2.1".parse()?;
    /// let key = Addr::from(client.to_canonical());
    /// assert_eq!(key.to_string(), "192.0.2.1");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    Addr,
    V4Addr,
    V6Addr
);
either_family!(
    /// A prefix of either family.
    ///
    /// It is as large as its IPv6 side. A table that holds one family should use that
    /// family's type.
    ///
    /// ```
    /// use slash_hash::{Prefix, V4Prefix, V6Prefix};
    /// use std::collections::HashSet;
    ///
    /// let mut blocked: HashSet<Prefix> = HashSet::new();
    /// blocked.insert(V4Prefix::new("192.0.2.0".parse()?, 24)?.into());
    /// blocked.insert(V6Prefix::new("2001:db8::".parse()?, 32)?.into());
    /// assert!(blocked.contains(&V4Prefix::new("192.0.2.9".parse()?, 24)?.into()));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    Prefix,
    V4Prefix,
    V6Prefix
);
either_family!(
    /// A route of either family.
    ///
    /// It is as large as its IPv6 side. A table that holds one family should use that
    /// family's type.
    ///
    /// ```
    /// use slash_hash::{Path, V6Path, V6Prefix};
    ///
    /// let network = V6Prefix::new("2001:db8::".parse()?, 32)?;
    /// let route = Path::from(V6Path::new(network, 7));
    /// assert_eq!(route.to_string(), "2001:db8::/32 path 7");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    Path,
    V4Path,
    V6Path,
    packed_eq
);

impl From<IpAddr> for Addr {
    fn from(addr: IpAddr) -> Self {
        match addr {
            IpAddr::V4(addr) => Self::V4(addr.into()),
            IpAddr::V6(addr) => Self::V6(addr.into()),
        }
    }
}
