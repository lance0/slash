//! What each key feeds a hasher, as contract section 4 defines them.

use core::hash::Hasher;

// A released tag is never reused or renumbered. 0 is never used.
pub(crate) const V4_ADDR: u8 = 1;
pub(crate) const V6_ADDR: u8 = 2;
pub(crate) const V4_PREFIX: u8 = 3;
pub(crate) const V6_PREFIX: u8 = 4;
pub(crate) const V4_PATH: u8 = 5;
pub(crate) const V6_PATH: u8 = 6;

/// The first word: the tag in the top 8 bits, the payload below it.
#[inline]
pub(crate) fn head(tag: u8, payload: u64) -> u64 {
    debug_assert!(payload >> 56 == 0, "payload overlaps the tag");
    u64::from(tag) << 56 | payload
}

/// Writes the first word, then the address in one piece. Fx mixes 16 bytes far better than
/// two words: see design section 2.
#[inline]
pub(crate) fn write_v6<H: Hasher>(state: &mut H, first: u64, addr: &[u8; 16]) {
    state.write_u64(first);
    state.write(addr);
}
