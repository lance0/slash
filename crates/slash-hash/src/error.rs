use core::fmt;

/// Why a prefix could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PrefixError {
    /// The prefix length is longer than the address.
    LengthOutOfRange {
        /// The length that was given.
        len: u8,
        /// The longest length this address family allows.
        max: u8,
    },
    /// The address has bits set past the prefix length.
    HostBitsSet,
}

impl fmt::Display for PrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthOutOfRange { len, max } => {
                write!(
                    f,
                    "prefix length {len} is out of range, the maximum is {max}"
                )
            }
            Self::HostBitsSet => f.write_str("address has host bits set"),
        }
    }
}

impl core::error::Error for PrefixError {}
