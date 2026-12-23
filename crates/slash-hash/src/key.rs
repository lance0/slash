use core::fmt;
use core::hash::{Hash, Hasher};
use core::net::{Ipv4Addr, Ipv6Addr};

use crate::encode::{self, head};
use crate::error::PrefixError;

// Sizes are part of the contract (SPEC section 2). `repr(C)` fixes the layout, and
// these catch a change to it.
const _: () = assert!(size_of::<V6Prefix>() == 17 && align_of::<V6Prefix>() == 1);
const _: () = assert!(size_of::<V4Prefix>() == 5 && align_of::<V4Prefix>() == 1);

/// An IPv6 network: an address with its host bits cleared, and a length from 0 to 128.
///
/// An IPv4-mapped address such as `::ffff:192.0.2.1` stays IPv6. If your input mixes
/// both forms, call [`IpAddr::to_canonical`](core::net::IpAddr::to_canonical) first.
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
    fn hash<H: Hasher>(&self, state: &mut H) {
        let first = head(encode::V6_PREFIX, u64::from(self.len));
        encode::write_v6(state, first, self.addr);
    }
}

impl fmt::Display for V6Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr(), self.len)
    }
}

impl fmt::Debug for V6Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// An IPv4 network: an address with its host bits cleared, and a length from 0 to 32.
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

impl Hash for V4Prefix {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let addr = u64::from(u32::from_be_bytes(self.addr));
        let payload = addr << 6 | u64::from(self.len);
        state.write_u64(head(encode::V4_PREFIX, payload));
    }
}

impl fmt::Display for V4Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr(), self.len)
    }
}

impl fmt::Debug for V4Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
