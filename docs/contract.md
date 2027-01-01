# slash v0.1 contract

- **Status:** defines v0.1, the first release
- **Names:** project and repository `slash`, package `slash-hash`, import `slash_hash`
- **Tagline:** Hashing for network keys

slash gives Rust programs checked keys for IPv6 and IPv4 addresses, prefixes and routes. They work in any Rust map with any hasher.

This page says what you can rely on in v0.1: the keys, the API, what each key feeds a hasher, and the gates for the release. The [design](design.md) says why, and how it is measured. The [crate map](crate-map.md) shows how the code is laid out and was built. The [roadmap](../ROADMAP.md) is a proposal, and nothing in it is part of v0.1.

## 1. What v0.1 promises

1. **IPv6 and IPv4 as equals.** Every key, test and benchmark covers both.
2. **Canonical.** A key that exists is valid, and one network has exactly one key. Bad lengths are errors and are never clamped.
3. **Exact.** Different keys always feed a hasher different words. Section 4 defines those words, so tests can check them.
4. **Fast-hasher ready.** Runs of neighboring IPv4 and IPv6 networks spread well under Fx on 64-bit machines, where plain `Ipv6Addr` keys can cluster.
5. **Tight paths.** A route plus its Add-Path ID has no padding.
6. **Drop-in and plain.** Ordinary `Hash` and `Eq`, `no_std`, no dependencies, no unsafe code, no feature flags.

### What it adds over what you already have

A bare prefix is **not** smaller than the alternatives. `(Ipv4Addr, u8)` and `ipnet::Ipv4Net` are already 5 bytes, and their IPv6 versions are already 17.

slash adds padding-free path keys, defined hash words, and good spread for runs of IPv6 networks under Fx. It is not the first with one key per network, which `cidr` and `ip_network` also give. Use `ipnet` or `cidr` to work with networks, and slash to look them up. The [comparison](comparison.md) has the details.

### Not in v0.1

Anything in the [roadmap](../ROADMAP.md), plus a new hash function, a map type, an engine, seed handling and longest-prefix match.

## 2. Keys

| Type | Identity | Size |
|---|---|---|
| `V6Addr` | 128 address bits | 16 |
| `V4Addr` | 32 address bits | 4 |
| `V6Prefix` | network address + length 0 to 128 | 17 |
| `V4Prefix` | network address + length 0 to 32 | 5 |
| `V6Path` | `V6Prefix` + 32-bit path ID | 21 |
| `V4Path` | `V4Prefix` + 32-bit path ID | 9 |
| `Addr`, `Prefix`, `Path` | either family | 17, 18, 22 |

A table that holds one family should use that family's type. The mixed enums are as large as their IPv6 side.

### Layout

- Structs are `#[repr(C)]` with byte-array and `u8` fields only.
- Mixed enums are `#[repr(u8)]`, with `V4 = 4` and `V6 = 6`.
- **Promised:** the sizes above, alignment 1 and no padding. Compile-time assertions check size and alignment.
- **Not promised yet:** the order of the bytes, and the size of `Option<Key>`. The byte layout becomes public in v0.6.
- Never use `#[repr(C)]` alone on the enums. It makes the tag a C `int`, and `Prefix` grows from 18 to 24 bytes.

### Identity rules

- A prefix is stored with its host bits cleared. `/0` stores an all-zero address.
- An IPv4-mapped IPv6 address such as `::ffff:192.0.2.1` stays IPv6. If your input mixes both forms, call the standard library's `IpAddr::to_canonical` before you build the key.
- A path ID is any `u32`, zero included. "No path ID" is a different key type, not path ID zero.
- Path IDs are chosen by each sender ([RFC 7911](https://www.rfc-editor.org/rfc/rfc7911.html), section 2). A table that holds more than one peer needs the peer in the key: `(peer, V6Path)`.
- **Link-local addresses are not unique across interfaces.** `fe80::1` can be a different host on every link. Until v0.2 adds a scoped key, use `(interface, V6Addr)`.

## 3. API

```rust
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[repr(C)]
pub struct V6Addr(/* [u8; 16] */);
impl V6Addr {
    pub const fn new(addr: Ipv6Addr) -> Self;
    pub const fn addr(self) -> Ipv6Addr;
}
impl From<Ipv6Addr> for V6Addr {}

#[repr(C)]
pub struct V6Prefix { /* addr: [u8; 16], len: u8 */ }
impl V6Prefix {
    /// Clears host bits. Fails only on a bad length.
    pub const fn new(addr: Ipv6Addr, len: u8) -> Result<Self, PrefixError>;
    /// Also refuses an address with host bits set.
    pub const fn strict(addr: Ipv6Addr, len: u8) -> Result<Self, PrefixError>;
    pub const fn addr(self) -> Ipv6Addr;
    pub const fn prefix_len(self) -> u8;
}

#[repr(C)]
pub struct V6Path { /* len: u8, path_id: [u8; 4], addr: [u8; 16] */ }
impl V6Path {
    pub const fn new(prefix: V6Prefix, path_id: u32) -> Self;
    pub const fn prefix(self) -> V6Prefix;
    pub const fn path_id(self) -> u32;
}

// V4Addr, V4Prefix and V4Path mirror these with Ipv4Addr.

#[repr(u8)]
pub enum Addr   { V4(V4Addr) = 4,   V6(V6Addr) = 6 }    // also From<IpAddr>
#[repr(u8)]
pub enum Prefix { V4(V4Prefix) = 4, V6(V6Prefix) = 6 }
#[repr(u8)]
pub enum Path   { V4(V4Path) = 4,   V6(V6Path) = 6 }
// Each enum has From for both of its variants.

#[non_exhaustive]
pub enum PrefixError {
    LengthOutOfRange { len: u8, max: u8 },
    HostBitsSet,
}
```

- Every key is `Copy + Eq + Hash + Debug + Display`. `Debug` prints the same text as `Display`: `2001:db8::/32`, `2001:db8::/32 path 7`.
- `PrefixError` is `Copy + Eq + Debug`, and implements `Display` and `core::error::Error`.
- Fields are private.
- Use `new` for received routes, where [RFC 4271](https://www.rfc-editor.org/rfc/rfc4271.html), section 4.3, calls the trailing bits irrelevant. Use `strict` for config, where they are probably a typo.

```rust
// Count requests per IPv6 customer network. Host bits are cleared for you.
let mut hits: HashMap<V6Prefix, u32> = HashMap::new();
*hits.entry(V6Prefix::new(client, 64)?).or_default() += 1;

// A route table with both families and Add-Path IDs.
let mut routes: HashMap<Path, RouteId> = HashMap::new();
routes.insert(V6Path::new(V6Prefix::new(net, 48)?, 7).into(), id);
```

## 4. Hash encoding

IPv4 keys write a first word with `Hasher::write_u64`, then at most one more write. IPv6 keys write one IPv6 block with `Hasher::write`: 16 octets for a short `V6Prefix` or `V6Path`, and 24 octets for `V6Addr` or a longer `V6Prefix` or `V6Path`, described below. **The first word always carries the tag in its top 8 bits.** The tag names the type and fixes what follows.

| Tag | Type | First word, below the tag | Writes |
|---|---|---|---|
| 1 | `V4Addr` | `addr` | one 8-octet word |
| 2 | `V6Addr` | `0` | one 24-octet long IPv6 block |
| 3 | `V4Prefix` | `addr << 8 \| len` | one 8-octet word |
| 4 | `V6Prefix` | `len` | one 16-octet short block for `len <= 64`, else one 24-octet long block |
| 5 | `V4Path` | `addr << 8 \| len` | one 8-octet word, then `path_id` with `write_u32` |
| 6 | `V6Path` | `path_id << 8 \| len` | one 16-octet short block for `len <= 64`, else one 24-octet long block |

Tag 0 is never used. Tags 7 and up are for the [roadmap](../ROADMAP.md).

- `addr` is the IPv4 address as a number, first octet highest.
- A **short IPv6 block** (`V6Prefix` or `V6Path`, `len <= 64`) is one `Hasher::write` of 16 octets. Its first 8 octets are the top 64 bits of the address in network order; its last 8 octets are the first word (tag, length, path ID) in little-endian order. The low 64 bits of the address are zero for these lengths, so the word takes their place. The tag is still in the top 8 bits of that word.
- A **long IPv6 block** (`V6Addr`, or `V6Prefix` or `V6Path` with `len > 64`) is one `Hasher::write` of 24 octets. Its first 8 octets are the first word (tag, length, path ID; `0` below the tag for `V6Addr`) in little-endian order; its last 16 octets are the address in network order. [Design section 2](design.md#2-decisions) says why the address is kept in one block.
- The enums write exactly what the key inside them writes. Implement their `Hash` by hand, because a derived one adds a discriminant. The enum's 4 or 6 is never hashed.
- The tag is written in single-family tables too. Without it, the address `0.0.0.24` and the prefix `0.0.0.0/24` would be the same word.

### Test vectors

`u64` words are 16 hex digits and `u32` words are 8 hex digits. IPv6 blocks are shown as one 16- or 24-byte write, in octet order.

| Key | Writes |
|---|---|
| `192.0.2.1` | `01000000c0000201` |
| `2001:db8::1` | `000000000000000220010db8000000000000000000000001` |
| `0.0.0.0/0` | `0300000000000000` |
| `192.0.2.0/24` | `030000c000020018` |
| `::/0` | `00000000000000000000000000000004` |
| `2001:db8::/32` | `20010db8000000002000000000000004` |
| `2001:db8::/65` | `410000000000000420010db8000000000000000000000000` |
| `192.0.2.0/24` path 7 | `050000c000020018`, `00000007` |
| `2001:db8::/32` path 7 | `20010db8000000002007000000000006` |
| `2001:db8::/32` path 4294967295 | `20010db80000000020ffffffff000006` |
| `2001:db8::/65` path 7 | `410700000000000620010db8000000000000000000000000` |

The writes are the same on every platform. The digest depends on the hasher. Neither is a storage or wire format, and both may change before 1.0.

## 5. Gates

| Gate | v0.1 needs |
|---|---|
| **G0 Build** | Format, clippy, docs and tests pass. Builds for x86-64, aarch64 and one target with no std. No unsafe, no dependencies. |
| **G1 Keys** | Every size in section 2 is a compile-time assertion. Every key decodes back from its words. The mutants in design section 3 all fail a test. |
| **G2 Spread** | On 64-bit targets, with one pinned Fx version, every structured set is within the limits in design section 4, except the known patterns listed there. The hostile sets are run and reported. |
| **G3 Memory** | Allocated table bytes are published against the tuple and `ipnet`, both families. Prefix tables are no larger. Path tables are smaller. |
| **G4 Speed** | On public and scattered `hashbrown` tables of 200,000 keys or more, slash is no more than 15% slower than `ipnet` under the same hasher, except for the one case listed in design section 6. On consecutive IPv6 `/64`s under Fx, it is at least 10 times faster. Both by the rules in design section 6. |
| **G5 Publish** | README and docs match what was measured, losses included. Licenses in place. Package name checked again. |

Two later steps have gates of their own. Neither blocks v0.1.

| Gate | Needs |
|---|---|
| **M Mixer** | A new hash function beats **packed keys with plain Fx** by at least 10% on a deciding cell named in advance (design section 5). |
| **R rustbgpd** | A separate decision, with a bar set in rustbgpd's own tracker (design section 7). |

Write the limits down before measuring. If one changes afterwards, say so and rerun.

## 6. Security

slash provides no additional collision-resistance guarantee; security depends on the chosen hasher and workload.

In practice, if someone you don't trust can choose the keys, use a randomly seeded hasher built for that, such as the standard library's default. Colliding keys for Fx are easy to construct, and the test suite includes a set of them (design section 4). The README puts this section next to its first Fx example.

## References

- [Rust `Hash` contract](https://doc.rust-lang.org/stable/std/hash/trait.Hash.html)
- [Rust type layout](https://doc.rust-lang.org/reference/type-layout.html)
- [rustc-hash source](https://github.com/rust-lang/rustc-hash/blob/main/src/lib.rs), the Fx hasher
- [hashbrown](https://github.com/rust-lang/hashbrown), the table behind std's `HashMap`
- [ipnet source](https://docs.rs/ipnet/latest/src/ipnet/ipnet.rs.html)
