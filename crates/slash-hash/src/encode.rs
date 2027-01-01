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

/// Writes the first word and the address as one 24-octet block: the first word in
/// little-endian order, then the 16 address octets in network order. The byte stream matches
/// a word followed by an address on little-endian machines, while SipHash handles one write
/// instead of two. Fx still folds the block as bytes: see design section 2.
#[inline]
pub(crate) fn write_v6<H: Hasher>(state: &mut H, first: u64, addr: &[u8; 16]) {
    let mut block = [0u8; 24];
    block[..8].copy_from_slice(&first.to_le_bytes());
    block[8..].copy_from_slice(addr);
    state.write(&block);
}

/// Keeps the long IPv6 arm from being if-converted into the short one. On aarch64, LLVM
/// otherwise computes both encodings and selects with `csel`, so every short lookup pays for
/// a long hash too. `black_box(())` emits no code and only stops that conversion.
#[inline(always)]
pub(crate) fn keep_long_arm_separate() {
    core::hint::black_box(());
}

/// IPv6 prefix with length 64 or less: the low 64 bits of the address are zero, so the first
/// word (tag, length, path ID) takes their place. One 16-octet write replaces the word and
/// address writes, and Fx still folds the block as bytes. The first 8 octets are the top
/// 64 bits of the address, the last 8 the first word in little-endian order.
#[inline]
pub(crate) fn write_v6_short<H: Hasher>(state: &mut H, first: u64, addr: &[u8; 16]) {
    let mut block = [0u8; 16];
    block[..8].copy_from_slice(&addr[..8]);
    block[8..].copy_from_slice(&first.to_le_bytes());
    state.write(&block);
}
