//! The words each key feeds a hasher, as contract section 4 defines them.

use core::hash::Hasher;

// A released tag is never reused or renumbered. 0 is never used.
pub(crate) const V4_PREFIX: u8 = 3;
pub(crate) const V6_PREFIX: u8 = 4;

/// The first word: the tag in the top 8 bits, the payload below it.
pub(crate) fn head(tag: u8, payload: u64) -> u64 {
    debug_assert!(payload >> 56 == 0, "payload overlaps the tag");
    u64::from(tag) << 56 | payload
}

/// Copies the high half down, because Fx only carries bits upward. Applying it twice
/// gives `w` back, so it loses nothing.
fn fold(w: u64) -> u64 {
    w ^ (w >> 32)
}

/// Writes the first word, then both halves of the address.
pub(crate) fn write_v6<H: Hasher>(state: &mut H, first: u64, addr: [u8; 16]) {
    let addr = u128::from_be_bytes(addr);
    state.write_u64(first);
    state.write_u64(fold((addr >> 64) as u64));
    state.write_u64(fold(addr as u64));
}
